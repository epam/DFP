// Translates the integer kernels of the Java implementation (java/dfp) into Rust (rust/dfp/src/bid).
//
// It relies on javac's attributed syntax tree, so Java typing rules (binary numeric promotion, wrapping
// arithmetic, shift-distance masking, implicit narrowing in compound assignments, switch fall-through)
// are reproduced explicitly in the generated code. Only members reachable from the public Java API are
// emitted; string formatting and BigDecimal interop are hand-written on the Rust side.
//
// Usage (from the repository root): rust/tools/regenerate.sh

import com.sun.source.tree.*;
import com.sun.source.util.*;

import javax.lang.model.element.*;
import javax.lang.model.type.ArrayType;
import javax.lang.model.type.TypeKind;
import javax.lang.model.type.TypeMirror;
import javax.tools.*;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.util.*;
import java.util.stream.Collectors;

public class Transpiler {
    // Java class -> Rust module.
    static final Map<String, String> MODULES = new LinkedHashMap<>();

    static {
        MODULES.put("JavaImpl", "base");
        MODULES.put("JavaImplAdd", "add");
        MODULES.put("JavaImplCast", "cast");
        MODULES.put("JavaImplCastBinary64", "binary64");
        MODULES.put("JavaImplCmp", "cmp");
        MODULES.put("JavaImplDiv", "div");
        MODULES.put("JavaImplEtc", "misc");
        MODULES.put("JavaImplFma", "fma");
        MODULES.put("JavaImplMinMax", "min_max");
        MODULES.put("JavaImplMul", "mul");
        MODULES.put("JavaImplParse", "parse");
        MODULES.put("JavaImplRound", "round");
        MODULES.put("Decimal64Utils", "utils");
    }

    // Members that the Rust crate implements by hand (or does not provide).
    static final Set<String> HAND_WRITTEN = Set.of(
        "JavaImpl.fastToString", "JavaImpl.fastToScientificString", "JavaImpl.fastAppendToStringBuilder",
        "JavaImpl.fastScientificAppendToStringBuilder", "JavaImpl.fastAppendToAppendable",
        "JavaImpl.fastScientificAppendToAppendable", "JavaImpl.appendToRefImpl", "JavaImpl.toBigDecimal",
        "JavaImpl.fromBigDecimal", "JavaImpl.toDebugString", "JavaImpl.toParts", "JavaImpl.NULL",
        "JavaImpl.MIN_POSITIVE_VALUE", "JavaImpl.MAX_NEGATIVE_VALUE", "JavaImpl.fromInt32", "JavaImpl.isNull",
        "JavaImpl.signBit", "JavaImpl.negate", "JavaImpl.abs"
    );

    // Tables that Java loads from binary resources at class-initialization time.
    static final Map<String, Integer> RESOURCE_TABLES = new LinkedHashMap<>();

    static {
        for (String format : new String[]{"bid64", "binary64"}) {
            RESOURCE_TABLES.put("bid_breakpoints_" + format, 0);
            RESOURCE_TABLES.put("bid_multipliers1_" + format, 0);
            RESOURCE_TABLES.put("bid_multipliers2_" + format, 0);
        }
    }

    static final Set<String> RUST_KEYWORDS = Set.of("as", "async", "await", "box", "const", "crate", "dyn", "enum",
        "extern", "fn", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref", "self", "struct",
        "super", "trait", "type", "unsafe", "use", "where", "yield", "macro", "override", "priv", "virtual");

    Trees trees;
    SourcePositions positions;
    final Map<Tree, TypeMirror> types = new IdentityHashMap<>();
    final Map<Tree, Element> elements = new IdentityHashMap<>();
    final Map<Element, Member> members = new LinkedHashMap<>();
    final Set<Element> reachable = new LinkedHashSet<>();

    static final class Member {
        String javaClass;
        String module;
        Tree tree;
        CompilationUnitTree unit;
        String source;
        String rustName;
    }

    // State of the module / method currently being emitted.
    String currentModule;
    CompilationUnitTree unit;
    String source;
    final TreeMap<String, TreeSet<String>> imports = new TreeMap<>();
    final Set<String> localNamesInModule = new HashSet<>();
    TypeMirror returnType;
    final Set<Element> reassigned = new HashSet<>();
    final Deque<Jump> jumps = new ArrayDeque<>();
    int labelCounter;

    static final class Jump {
        final boolean isSwitch;
        String breakLabel;
        String continueLabel;
        boolean breakLabelUsed;
        boolean continueLabelUsed;

        Jump(boolean isSwitch) {
            this.isSwitch = isSwitch;
        }
    }

    public static void main(String[] args) throws IOException {
        if (args.length != 2) {
            System.err.println("usage: java Transpiler.java <java-source-dir> <rust-output-dir>");
            System.exit(2);
        }
        new Transpiler().run(Paths.get(args[0]), Paths.get(args[1]));
    }

    void run(Path javaDir, Path outDir) throws IOException {
        JavaCompiler compiler = ToolProvider.getSystemJavaCompiler();
        StandardJavaFileManager files = compiler.getStandardFileManager(null, null, StandardCharsets.UTF_8);
        List<Path> sources;
        try (var stream = Files.list(javaDir)) {
            sources = stream.filter(p -> p.toString().endsWith(".java")).sorted().collect(Collectors.toList());
        }
        JavacTask task = (JavacTask) compiler.getTask(null, files, null, List.of("-proc:none"), null,
            files.getJavaFileObjectsFromPaths(sources));
        List<CompilationUnitTree> units = new ArrayList<>();
        task.parse().forEach(units::add);
        task.analyze();
        trees = Trees.instance(task);
        positions = trees.getSourcePositions();

        for (CompilationUnitTree u : units) {
            String text = u.getSourceFile().getCharContent(true).toString();
            new TreePathScanner<Void, Void>() {
                @Override
                public Void scan(Tree tree, Void unused) {
                    if (tree != null) {
                        TreePath path = new TreePath(getCurrentPath(), tree);
                        TypeMirror type = trees.getTypeMirror(path);
                        if (type != null)
                            types.put(tree, type);
                        Element element = trees.getElement(path);
                        if (element != null)
                            elements.put(tree, element);
                    }
                    return super.scan(tree, unused);
                }
            }.scan(new TreePath(u), null);

            for (Tree typeDecl : u.getTypeDecls()) {
                if (!(typeDecl instanceof ClassTree))
                    continue;
                ClassTree c = (ClassTree) typeDecl;
                String className = c.getSimpleName().toString();
                if (!MODULES.containsKey(className))
                    continue;
                for (Tree m : c.getMembers()) {
                    if (m instanceof MethodTree || m instanceof VariableTree) {
                        Element e = elements.get(m);
                        Member member = new Member();
                        member.javaClass = className;
                        member.module = MODULES.get(className);
                        member.tree = m;
                        member.unit = u;
                        member.source = text;
                        members.put(e, member);
                    }
                }
            }
        }

        findRoots(units);
        nameMembers();
        emitModules(outDir);
    }

    // ---------------------------------------------------------------- reachability

    static String key(Member m) {
        String name = m.tree instanceof MethodTree
            ? ((MethodTree) m.tree).getName().toString()
            : ((VariableTree) m.tree).getName().toString();
        return m.javaClass + "." + name;
    }

    void findRoots(List<CompilationUnitTree> units) {
        Deque<Element> queue = new ArrayDeque<>();
        for (CompilationUnitTree u : units) {
            for (Tree typeDecl : u.getTypeDecls()) {
                String name = ((ClassTree) typeDecl).getSimpleName().toString();
                if (!name.equals("Decimal64Utils") && !name.equals("Decimal64"))
                    continue;
                for (Element e : references(typeDecl)) {
                    Member m = members.get(e);
                    // Decimal64Utils/Decimal64 are the public API: its implementation targets are the roots.
                    if (m != null && !m.javaClass.equals("Decimal64Utils"))
                        queue.add(e);
                }
            }
        }
        while (!queue.isEmpty()) {
            Element e = queue.poll();
            Member m = members.get(e);
            if (m == null || reachable.contains(e) || HAND_WRITTEN.contains(key(m)))
                continue;
            reachable.add(e);
            queue.addAll(references(m.tree));
        }
    }

    List<Element> references(Tree tree) {
        List<Element> result = new ArrayList<>();
        new TreeScanner<Void, Void>() {
            @Override
            public Void visitIdentifier(IdentifierTree t, Void v) {
                add(t);
                return super.visitIdentifier(t, v);
            }

            @Override
            public Void visitMemberSelect(MemberSelectTree t, Void v) {
                add(t);
                return super.visitMemberSelect(t, v);
            }

            void add(Tree t) {
                Element e = elements.get(t);
                if (e != null && members.containsKey(e))
                    result.add(e);
            }
        }.scan(tree, null);
        return result;
    }

    // ---------------------------------------------------------------- naming

    static String snake(String name) {
        StringBuilder sb = new StringBuilder();
        for (int i = 0; i < name.length(); i++) {
            char c = name.charAt(i);
            if (Character.isUpperCase(c)) {
                boolean boundary = i > 0 && name.charAt(i - 1) != '_'
                    && (Character.isLowerCase(name.charAt(i - 1))
                    || (i + 1 < name.length() && Character.isLowerCase(name.charAt(i + 1))));
                if (boundary)
                    sb.append('_');
                sb.append(Character.toLowerCase(c));
            } else {
                sb.append(c);
            }
        }
        String s = sb.toString().replaceAll("^_+", "");
        return RUST_KEYWORDS.contains(s) ? s + "_" : s;
    }

    static String local(Name name) {
        String s = name.toString();
        return RUST_KEYWORDS.contains(s) ? s + "_" : s;
    }

    void nameMembers() {
        Map<String, List<Element>> byName = new LinkedHashMap<>();
        for (Element e : reachable) {
            Member m = members.get(e);
            if (m.tree instanceof MethodTree) {
                m.rustName = snake(((MethodTree) m.tree).getName().toString());
                byName.computeIfAbsent(m.module + "::" + m.rustName, k -> new ArrayList<>()).add(e);
            } else {
                m.rustName = ((VariableTree) m.tree).getName().toString().toUpperCase(Locale.ROOT).replaceAll("^_+", "");
            }
        }
        // Rust has no overloading: disambiguate by parameter types.
        for (List<Element> overloads : byName.values()) {
            if (overloads.size() < 2)
                continue;
            int arity = ((ExecutableElement) overloads.get(0)).getParameters().size();
            for (Element e : overloads)
                if (((ExecutableElement) e).getParameters().size() != arity)
                    throw new UnsupportedOperationException("overloads of different arity: " + e);
            for (int i = 0; i < arity; i++) {
                int index = i;
                List<String> kinds = overloads.stream()
                    .map(e -> shortType(((ExecutableElement) e).getParameters().get(index).asType()))
                    .collect(Collectors.toList());
                if (kinds.stream().distinct().count() > 1)
                    for (int j = 0; j < kinds.size(); j++)
                        members.get(overloads.get(j)).rustName += "_" + kinds.get(j);
            }
        }
    }

    String shortType(TypeMirror t) {
        switch (t.getKind()) {
            case INT:
                return "i32";
            case LONG:
                return "i64";
            case CHAR:
                return "char";
            case DOUBLE:
                return "f64";
            default:
                String s = t.toString();
                return snake(s.substring(s.lastIndexOf('.') + 1));
        }
    }

    // ---------------------------------------------------------------- module emission

    void emitModules(Path outDir) throws IOException {
        Files.createDirectories(outDir);
        List<String> modules = new ArrayList<>();
        for (String module : MODULES.values()) {
            List<Member> list = reachable.stream().map(members::get).filter(m -> m.module.equals(module))
                .collect(Collectors.toList());
            if (list.isEmpty())
                continue;
            // Source order.
            list.sort(Comparator.comparingLong(m -> positions.getStartPosition(m.unit, m.tree)));
            modules.add(module);
            currentModule = module;
            imports.clear();
            localNamesInModule.clear();
            list.forEach(m -> localNamesInModule.add(m.rustName));

            StringBuilder body = new StringBuilder();
            for (Member m : list) {
                unit = m.unit;
                source = m.source;
                if (m.tree instanceof MethodTree)
                    emitMethod(body, m);
                else
                    emitField(body, m);
            }

            StringBuilder out = new StringBuilder();
            out.append("// @generated by rust/tools/java2rust/Transpiler.java from ")
                .append(list.get(0).javaClass).append(".java. Do not edit by hand.\n\n");
            for (var entry : imports.entrySet()) {
                String names = String.join(", ", entry.getValue());
                out.append("use ").append(entry.getKey()).append("::");
                out.append(entry.getValue().size() == 1 ? names : "{" + names + "}").append(";\n");
            }
            if (!imports.isEmpty())
                out.append('\n');
            out.append(body);
            Files.writeString(outDir.resolve(module + ".rs"), out.toString());
        }

        StringBuilder mod = new StringBuilder();
        mod.append("//! Integer kernels of the BID64 format, translated from the Java implementation.\n");
        mod.append("//!\n//! Values are carried as `i64` to keep Java's signed comparison semantics.\n\n");
        mod.append("// The code below mirrors the Java/C sources line by line, so style lints are not useful here.\n");
        mod.append("#![allow(\n    clippy::all,\n    non_snake_case,\n    unused_assignments,\n");
        mod.append("    unused_mut,\n    unused_parens,\n    unused_variables\n)]\n\n");
        mod.append("pub(crate) mod support;\n");
        modules.stream().sorted().forEach(m -> mod.append("pub(crate) mod ").append(m).append(";\n"));
        Files.writeString(outDir.resolve("mod.rs"), mod.toString());
        System.out.println("generated " + modules.size() + " modules, " + reachable.size() + " members");
    }

    // ---------------------------------------------------------------- comments

    static List<String> commentsIn(String text) {
        List<String> result = new ArrayList<>();
        int i = 0;
        while (i < text.length()) {
            if (text.startsWith("//", i)) {
                int end = text.indexOf('\n', i);
                end = end < 0 ? text.length() : end;
                result.add(text.substring(i + 2, end).stripTrailing());
                i = end;
            } else if (text.startsWith("/*", i)) {
                int end = text.indexOf("*/", i + 2);
                end = end < 0 ? text.length() : end;
                for (String line : text.substring(i + 2, end).split("\n")) {
                    String stripped = line.strip().replaceFirst("^\\*+ ?", "");
                    result.add(stripped.isEmpty() ? "" : " " + stripped);
                }
                while (!result.isEmpty() && result.get(result.size() - 1).isEmpty())
                    result.remove(result.size() - 1);
                i = end + 2;
            } else {
                i++;
            }
        }
        return result;
    }

    void emitComments(StringBuilder out, long from, long to, String indent) {
        if (from < 0 || to <= from)
            return;
        List<String> comments = commentsIn(source.substring((int) from, (int) to));
        // Strip Javadoc markup.
        comments.replaceAll(c -> c.replaceAll("\\{@(?:code|link) ([^}]*)}", "`$1`").replaceAll("</?(?:p|pre)>", "")
            .stripTrailing());
        boolean started = false;
        for (String c : comments) {
            if (!started && c.isEmpty())
                continue;
            started = true;
            out.append(indent).append("//").append(c).append('\n');
        }
    }

    long start(Tree t) {
        return positions.getStartPosition(unit, t);
    }

    long end(Tree t) {
        return positions.getEndPosition(unit, t);
    }

    // Comments between the previous token and a member declaration.
    void emitLeadingComments(StringBuilder out, Tree member) {
        long pos = start(member);
        int from = (int) pos;
        while (from > 0) {
            int close = source.lastIndexOf('}', from - 1);
            int semi = source.lastIndexOf(';', from - 1);
            int open = source.lastIndexOf('{', from - 1);
            int boundary = Math.max(close, Math.max(semi, open));
            if (boundary < 0)
                return;
            // Ignore boundary characters that sit inside a comment.
            int lineStart = source.lastIndexOf('\n', boundary) + 1;
            String line = source.substring(lineStart, boundary).strip();
            if (line.startsWith("//") || line.startsWith("*") || line.startsWith("/*")) {
                from = lineStart;
                continue;
            }
            from = boundary + 1;
            break;
        }
        emitComments(out, from, pos, "");
    }

    // ---------------------------------------------------------------- types

    String rustType(TypeMirror t) {
        switch (t.getKind()) {
            case BOOLEAN:
                return "bool";
            case BYTE:
                return "i8";
            case SHORT:
                return "i16";
            case INT:
                return "i32";
            case LONG:
                return "i64";
            case CHAR:
                return "u16";
            case FLOAT:
                return "f32";
            case DOUBLE:
                return "f64";
            default:
                break;
        }
        // Local array variables only ever alias static tables.
        if (t.getKind() == TypeKind.ARRAY)
            return "&'static [" + rustType(((ArrayType) t).getComponentType()) + "]";
        String s = t.toString();
        s = s.substring(s.lastIndexOf('.') + 1);
        switch (s) {
            case "Decimal64Parts":
            case "FloatingPointStatusFlag":
                addImport("support", s);
                return s;
            case "BID_UINT128":
                addImport("support", "BidUint128");
                return "BidUint128";
            case "RoundingMode":
                addImport("crate", "RoundingMode");
                return "RoundingMode";
            default:
                throw new UnsupportedOperationException("type " + t);
        }
    }

    boolean isText(TypeMirror t) {
        String s = t.toString();
        return s.equals("java.lang.String") || s.equals("java.lang.CharSequence");
    }

    static boolean isIntegral(TypeKind k) {
        return k == TypeKind.BYTE || k == TypeKind.SHORT || k == TypeKind.INT || k == TypeKind.LONG || k == TypeKind.CHAR;
    }

    static TypeKind promote(TypeKind a, TypeKind b) {
        if (a == TypeKind.BOOLEAN)
            return TypeKind.BOOLEAN;
        if (a == TypeKind.DOUBLE || b == TypeKind.DOUBLE)
            return TypeKind.DOUBLE;
        if (a == TypeKind.FLOAT || b == TypeKind.FLOAT)
            return TypeKind.FLOAT;
        if (a == TypeKind.LONG || b == TypeKind.LONG)
            return TypeKind.LONG;
        return TypeKind.INT;
    }

    static String kindName(TypeKind k) {
        switch (k) {
            case BOOLEAN:
                return "bool";
            case BYTE:
                return "i8";
            case SHORT:
                return "i16";
            case INT:
                return "i32";
            case LONG:
                return "i64";
            case CHAR:
                return "u16";
            case FLOAT:
                return "f32";
            case DOUBLE:
                return "f64";
            default:
                throw new UnsupportedOperationException("kind " + k);
        }
    }

    void addImport(String module, String name) {
        String path = module.equals("crate") ? "crate" : "super::" + module;
        imports.computeIfAbsent(path, k -> new TreeSet<>()).add(name);
    }

    String referTo(Member m) {
        if (m.module.equals(currentModule))
            return m.rustName;
        if (localNamesInModule.contains(m.rustName)) {
            imports.computeIfAbsent("super", k -> new TreeSet<>()).add(m.module);
            return m.module + "::" + m.rustName;
        }
        addImport(m.module, m.rustName);
        return m.rustName;
    }

    // ---------------------------------------------------------------- fields

    void emitField(StringBuilder out, Member m) {
        VariableTree v = (VariableTree) m.tree;
        VariableElement e = (VariableElement) elements.get(v);
        TypeMirror type = e.asType();
        emitLeadingComments(out, v);
        String name = m.rustName;
        String resource = v.getName().toString().replaceFirst("_BID_UINT(128|256)$", "");
        if (RESOURCE_TABLES.containsKey(resource)) {
            addImport("support", "table_from_le_bytes");
            long size;
            try {
                size = Files.size(Paths.get(System.getProperty("dfp.data"), resource + ".bin"));
            } catch (IOException ex) {
                throw new RuntimeException(ex);
            }
            out.append("pub(crate) static ").append(name).append(": [i64; ").append(size / 8).append("] =\n")
                .append("    table_from_le_bytes(include_bytes!(\"../../data/").append(resource).append(".bin\"));\n\n");
            return;
        }
        ExpressionTree init = v.getInitializer();
        if (type.getKind() == TypeKind.ARRAY) {
            NewArrayTree array = (NewArrayTree) init;
            out.append("#[rustfmt::skip]\n");
            out.append("pub(crate) static ").append(name).append(": ").append(arrayType(type, array)).append(" = ");
            out.append(tableLiteral(array, ((ArrayType) type).getComponentType())).append(";\n\n");
        } else {
            returnType = null;
            out.append("pub(crate) const ").append(name).append(": ").append(rustType(type)).append(" = ")
                .append(expr(init, type.getKind()).text).append(";\n");
        }
    }

    String arrayType(TypeMirror type, NewArrayTree init) {
        TypeMirror component = ((ArrayType) type).getComponentType();
        int length = init.getInitializers().size();
        if (component.getKind() == TypeKind.ARRAY) {
            List<NewArrayTree> rows = init.getInitializers().stream().map(this::arrayInitializer)
                .collect(Collectors.toList());
            if (rows.stream().map(r -> r.getInitializers().size()).distinct().count() != 1)
                throw new UnsupportedOperationException("jagged array");
            return "[" + arrayType(component, rows.get(0)) + "; " + length + "]";
        }
        return "[" + rustType(component) + "; " + length + "]";
    }

    // A nested row is either spelled in place or names another table.
    NewArrayTree arrayInitializer(ExpressionTree t) {
        if (t instanceof NewArrayTree)
            return (NewArrayTree) t;
        return (NewArrayTree) ((VariableTree) members.get(elements.get(t)).tree).getInitializer();
    }

    // Keeps the layout and comments of the Java initializer, rewriting only braces and literals.
    String tableLiteral(NewArrayTree array, TypeMirror component) {
        int from = (int) start(array);
        int to = (int) end(array);
        from = source.indexOf('{', from);
        TreeMap<Integer, Object[]> replacements = new TreeMap<>();
        new TreeScanner<Void, Void>() {
            @Override
            public Void visitLiteral(LiteralTree t, Void v) {
                replace(t);
                return null;
            }

            @Override
            public Void visitUnary(UnaryTree t, Void v) {
                replace(t);
                return null;
            }

            @Override
            public Void visitBinary(BinaryTree t, Void v) {
                replace(t);
                return null;
            }

            @Override
            public Void visitIdentifier(IdentifierTree t, Void v) {
                replace(t);
                return null;
            }

            void replace(ExpressionTree t) {
                TypeKind k = component.getKind() == TypeKind.ARRAY
                    ? ((ArrayType) component).getComponentType().getKind() : component.getKind();
                if (types.get(t).getKind() == TypeKind.ARRAY)
                    k = null;
                replacements.put((int) start(t), new Object[]{(int) end(t), expr(t, k).text});
            }
        }.scan(array.getInitializers(), null);

        StringBuilder result = new StringBuilder();
        int i = from;
        while (i < to) {
            Object[] r = replacements.get(i);
            if (r != null) {
                result.append((String) r[1]);
                i = (int) r[0];
            } else if (source.startsWith("//", i)) {
                int eol = source.indexOf('\n', i);
                result.append(source, i, eol);
                i = eol;
            } else if (source.startsWith("/*", i)) {
                int close = source.indexOf("*/", i + 2) + 2;
                result.append(source, i, close);
                i = close;
            } else {
                char c = source.charAt(i++);
                result.append(c == '{' ? '[' : c == '}' ? ']' : c);
            }
        }
        return result.toString().replaceAll("[ \t]+\n", "\n");
    }

    // ---------------------------------------------------------------- methods

    void emitMethod(StringBuilder out, Member m) {
        MethodTree method = (MethodTree) m.tree;
        ExecutableElement e = (ExecutableElement) elements.get(method);
        reassigned.clear();
        jumps.clear();
        labelCounter = 0;
        new TreeScanner<Void, Void>() {
            @Override
            public Void visitAssignment(AssignmentTree t, Void v) {
                mark(t.getVariable());
                return super.visitAssignment(t, v);
            }

            @Override
            public Void visitCompoundAssignment(CompoundAssignmentTree t, Void v) {
                mark(t.getVariable());
                return super.visitCompoundAssignment(t, v);
            }

            @Override
            public Void visitUnary(UnaryTree t, Void v) {
                if (isIncrement(t.getKind()))
                    mark(t.getExpression());
                return super.visitUnary(t, v);
            }

            void mark(Tree target) {
                Element el = elements.get(target);
                if (el != null)
                    reassigned.add(el);
            }
        }.scan(method.getBody(), null);

        emitLeadingComments(out, method);
        returnType = e.getReturnType();
        List<String> params = new ArrayList<>();
        List<String> generics = new ArrayList<>();
        for (VariableTree p : method.getParameters()) {
            VariableElement pe = (VariableElement) elements.get(p);
            TypeMirror t = pe.asType();
            String name = local(p.getName());
            if (isText(t)) {
                String g = "S" + (generics.isEmpty() ? "" : String.valueOf(generics.size() + 1));
                generics.add(g);
                addImport("support", "CharSeq");
                params.add(name + ": &" + g);
            } else if (t.getKind().isPrimitive()) {
                params.add((reassigned.contains(pe) ? "mut " : "") + name + ": " + rustType(t));
            } else if (t.toString().endsWith("RoundingMode")) {
                params.add(name + ": " + rustType(t));
            } else {
                params.add(name + ": &mut " + rustType(t));
            }
        }
        out.append("pub(crate) fn ").append(m.rustName);
        if (!generics.isEmpty())
            out.append(generics.stream().map(g -> g + ": CharSeq + ?Sized").collect(Collectors.joining(", ", "<", ">")));
        out.append('(').append(String.join(", ", params)).append(')');
        if (alwaysThrows(method))
            out.append(" -> !");
        else if (returnType.getKind() != TypeKind.VOID)
            out.append(" -> ").append(rustType(returnType));
        out.append(' ');
        block(out, method.getBody(), "");
        out.append("\n\n");
    }

    static boolean alwaysThrows(MethodTree method) {
        List<? extends StatementTree> s = method.getBody().getStatements();
        return s.size() == 1 && s.get(0) instanceof ThrowTree;
    }

    // ---------------------------------------------------------------- statements

    void block(StringBuilder out, BlockTree block, String indent) {
        out.append("{\n");
        String inner = indent + "    ";
        long previous = start(block) + 1;
        for (StatementTree s : block.getStatements()) {
            emitComments(out, previous, start(s), inner);
            statement(out, s, inner);
            previous = end(s);
        }
        emitComments(out, previous, end(block) - 1, inner);
        out.append(indent).append('}');
    }

    // A statement used as the body of if/loop: always rendered as a braced block.
    void body(StringBuilder out, StatementTree s, String indent) {
        if (s instanceof BlockTree) {
            block(out, (BlockTree) s, indent);
        } else {
            out.append("{\n");
            statement(out, s, indent + "    ");
            out.append(indent).append('}');
        }
    }

    void statement(StringBuilder out, StatementTree s, String indent) {
        switch (s.getKind()) {
            case BLOCK:
                out.append(indent);
                block(out, (BlockTree) s, indent);
                out.append('\n');
                break;
            case VARIABLE:
                variable(out, (VariableTree) s, indent);
                break;
            case EXPRESSION_STATEMENT:
                expressionStatement(out, ((ExpressionStatementTree) s).getExpression(), indent);
                break;
            case RETURN: {
                ExpressionTree value = ((ReturnTree) s).getExpression();
                out.append(indent).append("return");
                if (value != null)
                    out.append(' ').append(expr(value, returnType.getKind()).text);
                out.append(";\n");
                break;
            }
            case IF: {
                out.append(indent);
                ifStatement(out, (IfTree) s, indent);
                out.append('\n');
                break;
            }
            case WHILE_LOOP: {
                WhileLoopTree loop = (WhileLoopTree) s;
                loop(out, indent, loop.getCondition(), loop.getStatement(), List.of(), false);
                break;
            }
            case DO_WHILE_LOOP: {
                DoWhileLoopTree loop = (DoWhileLoopTree) s;
                loop(out, indent, loop.getCondition(), loop.getStatement(), List.of(), true);
                break;
            }
            case FOR_LOOP: {
                ForLoopTree loop = (ForLoopTree) s;
                out.append(indent).append("{\n");
                String inner = indent + "    ";
                for (StatementTree init : loop.getInitializer())
                    statement(out, init, inner);
                loop(out, inner, loop.getCondition(), loop.getStatement(), loop.getUpdate(), false);
                out.append(indent).append("}\n");
                break;
            }
            case SWITCH:
                switchStatement(out, (SwitchTree) s, indent);
                break;
            case BREAK: {
                Jump jump = jumps.peek();
                if (((BreakTree) s).getLabel() != null)
                    throw new UnsupportedOperationException("labeled break");
                if (jump.breakLabel != null) {
                    jump.breakLabelUsed = true;
                    out.append(indent).append("break ").append(jump.breakLabel).append(";\n");
                } else {
                    out.append(indent).append("break;\n");
                }
                break;
            }
            case CONTINUE: {
                if (((ContinueTree) s).getLabel() != null)
                    throw new UnsupportedOperationException("labeled continue");
                Jump jump = jumps.stream().filter(j -> !j.isSwitch).findFirst().orElseThrow();
                if (jump.continueLabel != null) {
                    jump.continueLabelUsed = true;
                    out.append(indent).append("break ").append(jump.continueLabel).append(";\n");
                } else {
                    out.append(indent).append("continue;\n");
                }
                break;
            }
            case THROW:
                out.append(indent).append(panic((ThrowTree) s)).append(";\n");
                break;
            case ASSERT:
                out.append(indent).append("debug_assert!(")
                    .append(expr(((AssertTree) s).getCondition(), TypeKind.BOOLEAN).text).append(");\n");
                break;
            case EMPTY_STATEMENT:
                break;
            default:
                throw new UnsupportedOperationException(s.getKind() + ": " + s);
        }
    }

    void variable(StringBuilder out, VariableTree v, String indent) {
        VariableElement e = (VariableElement) elements.get(v);
        TypeMirror t = e.asType();
        out.append(indent).append("let ");
        if (reassigned.contains(e))
            out.append("mut ");
        out.append(local(v.getName())).append(": ").append(rustType(t));
        if (v.getInitializer() != null)
            out.append(" = ").append(expr(v.getInitializer(), t.getKind()).text);
        out.append(";\n");
    }

    void ifStatement(StringBuilder out, IfTree s, String indent) {
        out.append("if ").append(condition(s.getCondition())).append(' ');
        body(out, s.getThenStatement(), indent);
        StatementTree otherwise = s.getElseStatement();
        if (otherwise != null) {
            out.append(" else ");
            if (otherwise instanceof IfTree)
                ifStatement(out, (IfTree) otherwise, indent);
            else
                body(out, otherwise, indent);
        }
    }

    static ExpressionTree unparen(ExpressionTree t) {
        while (t instanceof ParenthesizedTree)
            t = ((ParenthesizedTree) t).getExpression();
        return t;
    }

    String condition(ExpressionTree t) {
        String s = expr(unparen(t), TypeKind.BOOLEAN).text;
        return s.startsWith("{") ? "(" + s + ")" : s;
    }

    static boolean containsContinue(Tree tree) {
        boolean[] found = {false};
        new TreeScanner<Void, Void>() {
            @Override
            public Void visitContinue(ContinueTree t, Void v) {
                found[0] = true;
                return null;
            }

            @Override
            public Void visitForLoop(ForLoopTree t, Void v) {
                return null;
            }

            @Override
            public Void visitWhileLoop(WhileLoopTree t, Void v) {
                return null;
            }

            @Override
            public Void visitDoWhileLoop(DoWhileLoopTree t, Void v) {
                return null;
            }
        }.scan(tree, null);
        return found[0];
    }

    void loop(StringBuilder out, String indent, ExpressionTree cond, StatementTree stmt,
              List<? extends ExpressionStatementTree> update, boolean testAtEnd) {
        Jump jump = new Jump(false);
        boolean needsInner = (testAtEnd || !update.isEmpty()) && containsContinue(stmt);
        if (needsInner)
            jump.continueLabel = "'body" + (++labelCounter);
        jumps.push(jump);

        boolean forever = cond == null || (unparen(cond) instanceof LiteralTree
            && Boolean.TRUE.equals(((LiteralTree) unparen(cond)).getValue()));
        out.append(indent);
        if (testAtEnd || forever)
            out.append("loop ");
        else
            out.append("while ").append(condition(cond)).append(' ');
        out.append("{\n");
        String inner = indent + "    ";
        List<? extends StatementTree> statements = stmt instanceof BlockTree
            ? ((BlockTree) stmt).getStatements() : List.of(stmt);
        String bodyIndent = inner;
        if (needsInner) {
            out.append(inner).append(jump.continueLabel).append(": {\n");
            bodyIndent = inner + "    ";
        }
        long previous = start(stmt) + 1;
        for (StatementTree s : statements) {
            emitComments(out, previous, start(s), bodyIndent);
            statement(out, s, bodyIndent);
            previous = end(s);
        }
        if (needsInner)
            out.append(inner).append("}\n");
        for (ExpressionStatementTree u : update)
            expressionStatement(out, u.getExpression(), inner);
        if (testAtEnd && !forever) {
            out.append(inner).append("if !(").append(condition(cond)).append(") {\n");
            out.append(inner).append("    break;\n");
            out.append(inner).append("}\n");
        }
        out.append(indent).append("}\n");
        jumps.pop();
    }

    // True if control never reaches the statement following `s`.
    boolean terminates(StatementTree s) {
        switch (s.getKind()) {
            case RETURN:
            case THROW:
            case CONTINUE:
            case BREAK:
                return true;
            case BLOCK: {
                List<? extends StatementTree> list = ((BlockTree) s).getStatements();
                return !list.isEmpty() && terminates(list.get(list.size() - 1));
            }
            case IF: {
                IfTree i = (IfTree) s;
                return i.getElseStatement() != null && terminates(i.getThenStatement()) && terminates(i.getElseStatement());
            }
            case EXPRESSION_STATEMENT: {
                ExpressionTree e = ((ExpressionStatementTree) s).getExpression();
                if (!(e instanceof MethodInvocationTree))
                    return false;
                Member m = members.get(elements.get(((MethodInvocationTree) e).getMethodSelect()));
                return m != null && alwaysThrows((MethodTree) m.tree);
            }
            default:
                return false;
        }
    }

    void switchStatement(StringBuilder out, SwitchTree s, String indent) {
        ExpressionTree selector = unparen(s.getExpression());
        TypeMirror selectorType = types.get(selector);
        boolean isEnum = !selectorType.getKind().isPrimitive();
        List<? extends CaseTree> cases = s.getCases();
        Jump jump = new Jump(true);
        jump.breakLabel = "'sw" + (++labelCounter);
        jumps.push(jump);

        StringBuilder arms = new StringBuilder();
        String inner = indent + "    ";
        List<String> patterns = new ArrayList<>();
        boolean hasDefault = false;
        boolean isDefaultGroup = false;
        for (int i = 0; i < cases.size(); i++) {
            CaseTree c = cases.get(i);
            ExpressionTree label = c.getExpression();
            if (label == null) {
                hasDefault = true;
                isDefaultGroup = true;
            } else if (isEnum) {
                rustType(selectorType);
                patterns.add("RoundingMode::" + camel(label.toString()));
            } else {
                Element el = elements.get(label);
                Member m = el == null ? null : members.get(el);
                patterns.add(m != null ? referTo(m) : expr(label, selectorType.getKind()).text);
            }
            if (c.getStatements().isEmpty() && i + 1 < cases.size())
                continue;

            // Collect this arm's statements, following fall-through into later cases.
            List<StatementTree> statements = new ArrayList<>();
            collect:
            for (int j = i; j < cases.size(); j++) {
                for (StatementTree st : cases.get(j).getStatements()) {
                    if (st instanceof BreakTree)
                        break collect;
                    statements.add(st);
                    if (terminates(st))
                        break collect;
                }
            }
            // An exhaustive match over the enum makes Java's default branch unreachable.
            if (isDefaultGroup && isEnum && cases.size() == 9) {
                isDefaultGroup = false;
                continue;
            }
            arms.append(inner).append(isDefaultGroup ? "_" : String.join(" | ", patterns)).append(" => {\n");
            for (StatementTree st : statements) {
                if (st instanceof BlockTree) {
                    // A case body wrapped in braces and ending with `break`.
                    List<? extends StatementTree> list = ((BlockTree) st).getStatements();
                    for (int k = 0; k < list.size(); k++)
                        if (!(list.get(k) instanceof BreakTree && k == list.size() - 1))
                            statement(arms, list.get(k), inner + "    ");
                } else {
                    statement(arms, st, inner + "    ");
                }
            }
            arms.append(inner).append("}\n");
            patterns.clear();
            isDefaultGroup = false;
        }
        jumps.pop();

        out.append(indent);
        if (jump.breakLabelUsed)
            out.append(jump.breakLabel).append(": {\n").append(indent);
        out.append("match ").append(expr(selector, isEnum ? null : selectorType.getKind()).text).append(" {\n");
        out.append(arms);
        if (!hasDefault)
            out.append(inner).append("_ => {}\n");
        out.append(indent).append("}\n");
        if (jump.breakLabelUsed)
            out.append(indent).append("}\n");
    }

    static String camel(String constant) {
        return Arrays.stream(constant.split("_"))
            .map(p -> p.charAt(0) + p.substring(1).toLowerCase(Locale.ROOT))
            .collect(Collectors.joining());
    }

    String panic(ThrowTree t) {
        NewClassTree n = (NewClassTree) t.getExpression();
        if (n.getArguments().isEmpty())
            return "panic!()";
        StringBuilder format = new StringBuilder();
        List<String> args = new ArrayList<>();
        flatten(n.getArguments().get(0), format, args);
        return "panic!(\"" + format + "\"" + (args.isEmpty() ? "" : ", " + String.join(", ", args)) + ")";
    }

    void flatten(ExpressionTree t, StringBuilder format, List<String> args) {
        if (t instanceof BinaryTree && types.get(t) != null && types.get(t).toString().equals("java.lang.String")) {
            flatten(((BinaryTree) t).getLeftOperand(), format, args);
            flatten(((BinaryTree) t).getRightOperand(), format, args);
        } else if (t instanceof LiteralTree && ((LiteralTree) t).getValue() instanceof String) {
            format.append(((String) ((LiteralTree) t).getValue()).replace("\\", "\\\\").replace("\"", "\\\"")
                .replace("{", "{{").replace("}", "}}"));
        } else {
            TypeMirror type = types.get(t);
            format.append("{}");
            if (type.getKind() == TypeKind.CHAR)
                args.add("char::from((" + expr(unparen(t), TypeKind.CHAR).text + ") as u8)");
            else if (type.getKind().isPrimitive())
                args.add(expr(unparen(t), type.getKind()).text);
            else if (type.toString().endsWith("RoundingMode"))
                args.add("format_args!(\"{:?}\", " + expr(t, null).text + ")");
            else
                args.add("\"?\"");
        }
    }

    static boolean isIncrement(Tree.Kind k) {
        return k == Tree.Kind.PREFIX_INCREMENT || k == Tree.Kind.PREFIX_DECREMENT
            || k == Tree.Kind.POSTFIX_INCREMENT || k == Tree.Kind.POSTFIX_DECREMENT;
    }

    void expressionStatement(StringBuilder out, ExpressionTree e, String indent) {
        if (e instanceof AssignmentTree) {
            AssignmentTree a = (AssignmentTree) e;
            TypeMirror t = types.get(a.getVariable());
            out.append(indent).append(expr(a.getVariable(), null).text).append(" = ")
                .append(t.getKind() == TypeKind.ARRAY ? "&" : "")
                .append(expr(a.getExpression(), t.getKind().isPrimitive() ? t.getKind() : null).text).append(";\n");
        } else if (e instanceof CompoundAssignmentTree) {
            CompoundAssignmentTree a = (CompoundAssignmentTree) e;
            out.append(indent).append(compound(a)).append(";\n");
        } else if (e instanceof UnaryTree && isIncrement(e.getKind())) {
            out.append(indent).append(step((UnaryTree) e)).append(";\n");
        } else {
            out.append(indent).append(expr(e, null).text).append(";\n");
        }
    }

    // ---------------------------------------------------------------- expressions

    // Precedence levels, higher binds tighter.
    static final int OR = 1, AND = 2, COMPARE = 3, BIT_OR = 4, BIT_XOR = 5, BIT_AND = 6, SHIFT = 7, ADD = 8, MUL = 9,
        CAST = 10, UNARY = 11, ATOM = 12;

    static final class Code {
        final String text;
        final int prec;

        Code(String text, int prec) {
            this.text = text;
            this.prec = prec;
        }

        String at(int required) {
            return prec < required ? "(" + text + ")" : text;
        }

        // As a method-call receiver.
        String receiver() {
            return at(ATOM);
        }
    }

    boolean isConstant(ExpressionTree t) {
        t = unparen(t);
        if (t instanceof LiteralTree)
            return true;
        if (t instanceof IdentifierTree || t instanceof MemberSelectTree) {
            Element e = elements.get(t);
            return e instanceof VariableElement && ((VariableElement) e).getConstantValue() != null
                && e.getKind() == ElementKind.FIELD;
        }
        if (t instanceof BinaryTree)
            return isConstant(((BinaryTree) t).getLeftOperand()) && isConstant(((BinaryTree) t).getRightOperand());
        if (t instanceof UnaryTree)
            return !isIncrement(t.getKind()) && isConstant(((UnaryTree) t).getExpression());
        if (t instanceof TypeCastTree)
            return isConstant(((TypeCastTree) t).getExpression());
        return false;
    }

    Long constantValue(ExpressionTree t) {
        t = unparen(t);
        Object v = null;
        if (t instanceof LiteralTree)
            v = ((LiteralTree) t).getValue();
        else if (elements.get(t) instanceof VariableElement)
            v = ((VariableElement) elements.get(t)).getConstantValue();
        if (v instanceof Character)
            return (long) (Character) v;
        return v instanceof Number ? ((Number) v).longValue() : null;
    }

    // Emits `t` converted to the Java primitive kind `target` (null: keep the expression's own type).
    Code expr(ExpressionTree t, TypeKind target) {
        if (t instanceof ParenthesizedTree)
            return expr(((ParenthesizedTree) t).getExpression(), target);
        if (t instanceof LiteralTree)
            return literal((LiteralTree) t, target);
        TypeMirror type = types.get(t);
        Code code = plain(t, target);
        if (target != null && type != null && type.getKind().isPrimitive() && type.getKind() != target
            && !producesTarget(t)) {
            return new Code(code.at(CAST) + " as " + kindName(target), CAST);
        }
        return code;
    }

    // Conditional expressions convert their branches themselves.
    boolean producesTarget(ExpressionTree t) {
        return t instanceof ConditionalExpressionTree;
    }

    Code literal(LiteralTree t, TypeKind target) {
        Object v = t.getValue();
        TypeKind own = types.get(t).getKind();
        TypeKind k = target != null ? target : own;
        if (v instanceof Boolean)
            return new Code(v.toString(), ATOM);
        if (v instanceof String)
            return new Code("\"" + v + "\".as_bytes()", ATOM);
        String text = source.substring((int) start(t), (int) end(t));
        if (v instanceof Character) {
            char c = (Character) v;
            String lit = c == 0 ? "'\\0'" : c < 128 ? text : null;
            if (lit == null)
                throw new UnsupportedOperationException("non-ascii char");
            return new Code(lit + " as " + kindName(k), CAST);
        }
        if (v instanceof Double || v instanceof Float)
            return new Code(Double.toString(((Number) v).doubleValue()), ATOM);
        long value = ((Number) v).longValue();
        String digits = text.replaceAll("[lL]$", "").replaceAll("_$", "");
        if (digits.length() > 1 && digits.startsWith("0") && Character.isDigit(digits.charAt(1)))
        {
            if (value != 0)
                throw new UnsupportedOperationException("octal literal " + text);
            digits = "0";
        }
        if (k == TypeKind.DOUBLE || k == TypeKind.FLOAT)
            return new Code(value + ".0", ATOM);
        if (value < 0) {
            // Either a hexadecimal bit pattern or a decimal literal that javac has merged with its minus sign.
            if (!digits.startsWith("0x") && !digits.startsWith("0X")) {
                if (value == (own == TypeKind.LONG ? Long.MIN_VALUE : Integer.MIN_VALUE))
                    return new Code((own == TypeKind.LONG ? "i64" : "i32") + "::MIN as " + kindName(k), CAST);
                return new Code(Long.toString(value), UNARY);
            }
            String unsigned = own == TypeKind.LONG ? "u64" : "u32";
            return new Code(digits + "_" + unsigned + " as " + kindName(k), CAST);
        }
        return new Code(digits, ATOM);
    }

    static boolean isBareInteger(Code c) {
        return c.text.matches("-?(0[xX][0-9a-fA-F_]+|[0-9][0-9_]*)");
    }

    // A literal or other expression used as the receiver of a method call needs an explicit type.
    String receiver(Code c, TypeKind k) {
        if (isBareInteger(c)) {
            // `-1.method()` would negate the result of the call.
            String typed = c.text + "_" + kindName(k);
            return c.text.startsWith("-") ? "(" + typed + ")" : typed;
        }
        return c.receiver();
    }

    Code plain(ExpressionTree t, TypeKind target) {
        switch (t.getKind()) {
            case IDENTIFIER:
            case MEMBER_SELECT:
                return name(t);
            case METHOD_INVOCATION:
                return invocation((MethodInvocationTree) t);
            case ARRAY_ACCESS: {
                ArrayAccessTree a = (ArrayAccessTree) t;
                return new Code(expr(a.getExpression(), null).receiver() + "[" + index(a.getIndex()) + "]", ATOM);
            }
            case CONDITIONAL_EXPRESSION: {
                ConditionalExpressionTree c = (ConditionalExpressionTree) t;
                TypeKind k = target != null ? target : types.get(t).getKind();
                Code first = expr(c.getTrueExpression(), k);
                // Give the expression a definite type even if both branches are literals.
                String typed = k.isPrimitive() && isIntegral(k) && unparen(c.getFalseExpression()) instanceof LiteralTree
                    ? receiver(first, k) : first.text;
                return new Code("if " + condition(c.getCondition()) + " { " + typed
                    + " } else { " + expr(c.getFalseExpression(), k).text + " }", OR);
            }
            case TYPE_CAST: {
                TypeCastTree c = (TypeCastTree) t;
                return expr(c.getExpression(), types.get(t).getKind());
            }
            case ASSIGNMENT: {
                AssignmentTree a = (AssignmentTree) t;
                TypeKind k = types.get(a.getVariable()).getKind();
                String v = expr(a.getVariable(), null).text;
                return new Code("{ " + v + " = " + expr(a.getExpression(), k).text + "; " + v + " }", ATOM);
            }
            case NEW_CLASS: {
                NewClassTree n = (NewClassTree) t;
                String type = rustType(types.get(t));
                String args = n.getArguments().stream().map(a -> expr(a, types.get(a).getKind()).text)
                    .collect(Collectors.joining(", "));
                return new Code(type + "::new(" + args + ")", ATOM);
            }
            default:
                break;
        }
        if (t instanceof BinaryTree)
            return binary((BinaryTree) t);
        if (t instanceof UnaryTree)
            return unary((UnaryTree) t);
        if (t instanceof CompoundAssignmentTree) {
            CompoundAssignmentTree a = (CompoundAssignmentTree) t;
            return new Code("{ " + compound(a) + "; " + expr(a.getVariable(), null).text + " }", ATOM);
        }
        throw new UnsupportedOperationException(t.getKind() + ": " + t);
    }

    String index(ExpressionTree t) {
        Code c = expr(t, TypeKind.INT);
        if (c.text.matches("[0-9]+"))
            return c.text;
        return c.at(CAST) + " as usize";
    }

    Code name(ExpressionTree t) {
        if (t instanceof MemberSelectTree) {
            MemberSelectTree s = (MemberSelectTree) t;
            String owner = s.getExpression().toString();
            String id = s.getIdentifier().toString();
            if (owner.equals("Long") || owner.equals("Integer")) {
                String type = owner.equals("Long") ? "i64" : "i32";
                switch (id) {
                    case "MIN_VALUE":
                        return new Code(type + "::MIN", ATOM);
                    case "MAX_VALUE":
                        return new Code(type + "::MAX", ATOM);
                    case "SIZE":
                        return new Code(owner.equals("Long") ? "64" : "32", ATOM);
                    default:
                        throw new UnsupportedOperationException(t.toString());
                }
            }
            if (id.equals("length")) {
                return new Code(expr(s.getExpression(), null).receiver() + ".len() as i32", CAST);
            }
        }
        Element e = elements.get(t);
        Member m = members.get(e);
        if (m != null)
            return new Code(referTo(m), ATOM);
        if (t instanceof MemberSelectTree) {
            MemberSelectTree s = (MemberSelectTree) t;
            return new Code(expr(s.getExpression(), null).receiver() + "." + local(s.getIdentifier()), ATOM);
        }
        return new Code(local(((IdentifierTree) t).getName()), ATOM);
    }

    Code invocation(MethodInvocationTree t) {
        ExpressionTree select = t.getMethodSelect();
        ExecutableElement method = (ExecutableElement) elements.get(select);
        String owner = method.getEnclosingElement().getSimpleName().toString();
        String name = method.getSimpleName().toString();
        List<? extends ExpressionTree> args = t.getArguments();

        List<String> a = new ArrayList<>();
        for (int i = 0; i < args.size(); i++) {
            TypeMirror p = method.getParameters().get(i).asType();
            ExpressionTree arg = args.get(i);
            if (p.getKind().isPrimitive()) {
                a.add(expr(arg, p.getKind()).text);
            } else if (isText(p)) {
                Element e = elements.get(unparen(arg));
                // Literals are already slices; parameters are already references.
                a.add(unparen(arg) instanceof LiteralTree || (e != null && e.getKind() == ElementKind.PARAMETER)
                    ? expr(arg, null).text : "&" + expr(arg, null).text);
            } else if (p.toString().endsWith("RoundingMode")) {
                a.add(expr(arg, null).text);
            } else {
                Element e = elements.get(unparen(arg));
                a.add(e != null && e.getKind() == ElementKind.PARAMETER
                    ? expr(arg, null).text : "&mut " + expr(arg, null).text);
            }
        }

        Member m = members.get(method);
        if (m != null)
            return new Code(referTo(m) + "(" + String.join(", ", a) + ")", ATOM);

        Code receiver = select instanceof MemberSelectTree
            ? expr(((MemberSelectTree) select).getExpression(), null) : null;
        TypeKind k0 = args.isEmpty() ? null : types.get(args.get(0)).getKind();
        switch (owner) {
            case "UnsignedLong":
            case "UnsignedInteger": {
                String u = owner.equals("UnsignedLong") ? "u64" : "u32";
                Map<String, String> ops = Map.of("isLess", "<", "isLessOrEqual", "<=", "isGreater", ">",
                    "isGreaterOrEqual", ">=");
                if (ops.containsKey(name)) {
                    TypeKind k = owner.equals("UnsignedLong") ? TypeKind.LONG : TypeKind.INT;
                    return new Code("(" + expr(args.get(0), k).at(CAST) + " as " + u + ") " + ops.get(name)
                        + " (" + expr(args.get(1), k).at(CAST) + " as " + u + ")", COMPARE);
                }
                addImport("support", "unsigned_" + snake(name));
                return new Code("unsigned_" + snake(name) + "(" + String.join(", ", a) + ")", ATOM);
            }
            case "Mul64Impl":
                addImport("support", snake(name));
                return new Code(snake(name) + "(" + String.join(", ", a) + ")", ATOM);
            case "Math":
                if (name.equals("abs"))
                    return new Code(receiver(expr(args.get(0), null), k0)
                        + (isIntegral(k0) ? ".wrapping_abs()" : ".abs()"), ATOM);
                if ((name.equals("min") || name.equals("max")) && isIntegral(method.getReturnType().getKind())) {
                    TypeKind k = method.getReturnType().getKind();
                    return new Code(receiver(expr(args.get(0), k), k) + "." + name + "(" + expr(args.get(1), k).text + ")", ATOM);
                }
                break;
            case "Long":
            case "Integer": {
                String type = owner.equals("Long") ? "i64" : "i32";
                TypeKind kind = owner.equals("Long") ? TypeKind.LONG : TypeKind.INT;
                if (name.equals("numberOfLeadingZeros"))
                    return new Code(receiver(expr(args.get(0), kind), kind) + ".leading_zeros() as i32", CAST);
                if (name.equals("numberOfTrailingZeros"))
                    return new Code(receiver(expr(args.get(0), kind), kind) + ".trailing_zeros() as i32", CAST);
                break;
            }
            case "Double":
                if (name.equals("doubleToRawLongBits"))
                    return new Code(receiver(expr(args.get(0), TypeKind.DOUBLE), TypeKind.DOUBLE) + ".to_bits() as i64", CAST);
                if (name.equals("longBitsToDouble"))
                    return new Code("f64::from_bits(" + expr(args.get(0), TypeKind.LONG).at(CAST) + " as u64)", ATOM);
                break;
            case "Float":
                if (name.equals("intBitsToFloat"))
                    return new Code("f32::from_bits(" + expr(args.get(0), TypeKind.INT).at(CAST) + " as u32)", ATOM);
                if (name.equals("floatToRawIntBits"))
                    return new Code(receiver(expr(args.get(0), TypeKind.FLOAT), TypeKind.FLOAT) + ".to_bits() as i32", CAST);
                break;
            case "Arrays":
                if (name.equals("binarySearch")) {
                    addImport("support", "binary_search");
                    return new Code("binary_search(&" + expr(args.get(0), null).text + ", "
                        + expr(args.get(1), TypeKind.LONG).text + ")", ATOM);
                }
                break;
            case "Character":
                if (name.equals("isWhitespace")) {
                    addImport("support", "is_whitespace");
                    return new Code("is_whitespace(" + expr(args.get(0), TypeKind.CHAR).text + ")", ATOM);
                }
                break;
            case "String":
            case "CharSequence":
                if (name.equals("charAt"))
                    return new Code(receiver.receiver() + ".char_at(" + a.get(0) + ")", ATOM);
                if (name.equals("length"))
                    return new Code(receiver.receiver() + ".length()", ATOM);
                if (name.equals("indexOf"))
                    return new Code(receiver.receiver() + ".index_of(" + expr(args.get(0), TypeKind.INT).text + ")", ATOM);
                break;
            default:
                break;
        }
        throw new UnsupportedOperationException("call " + owner + "." + name + " in " + t);
    }

    Code binary(BinaryTree t) {
        ExpressionTree l = t.getLeftOperand(), r = t.getRightOperand();
        TypeKind lk = types.get(l).getKind(), rk = types.get(r).getKind();
        Tree.Kind kind = t.getKind();

        if (kind == Tree.Kind.CONDITIONAL_AND || kind == Tree.Kind.CONDITIONAL_OR) {
            int prec = kind == Tree.Kind.CONDITIONAL_AND ? AND : OR;
            String op = prec == AND ? " && " : " || ";
            return new Code(expr(l, TypeKind.BOOLEAN).at(prec) + op + expr(r, TypeKind.BOOLEAN).at(prec + 1), prec);
        }

        if (kind == Tree.Kind.LEFT_SHIFT || kind == Tree.Kind.RIGHT_SHIFT || kind == Tree.Kind.UNSIGNED_RIGHT_SHIFT) {
            TypeKind result = lk == TypeKind.LONG ? TypeKind.LONG : TypeKind.INT;
            return shift(kind, expr(l, result), result, r);
        }

        TypeKind p = promote(lk, rk);
        switch (kind) {
            case EQUAL_TO:
            case NOT_EQUAL_TO:
            case LESS_THAN:
            case LESS_THAN_EQUAL:
            case GREATER_THAN:
            case GREATER_THAN_EQUAL: {
                // char comparisons stay in u16.
                boolean chars = (lk == TypeKind.CHAR && (rk == TypeKind.CHAR || r instanceof LiteralTree))
                    || (rk == TypeKind.CHAR && l instanceof LiteralTree);
                if (chars)
                    p = TypeKind.CHAR;
                Map<Tree.Kind, String> ops = Map.of(Tree.Kind.EQUAL_TO, "==", Tree.Kind.NOT_EQUAL_TO, "!=",
                    Tree.Kind.LESS_THAN, "<", Tree.Kind.LESS_THAN_EQUAL, "<=", Tree.Kind.GREATER_THAN, ">",
                    Tree.Kind.GREATER_THAN_EQUAL, ">=");
                Code a = expr(l, p), b = expr(r, p);
                // `x as T < y` does not parse in Rust, so casts are always parenthesized here.
                String left = a.prec == CAST || a.prec <= COMPARE ? "(" + a.text + ")" : a.text;
                String right = b.prec <= COMPARE ? "(" + b.text + ")" : b.text;
                return new Code(left + " " + ops.get(kind) + " " + right, COMPARE);
            }
            default:
                break;
        }

        Code a = expr(l, p), b = expr(r, p);
        switch (kind) {
            case AND:
                return new Code(a.at(BIT_AND) + " & " + b.at(BIT_AND + 1), BIT_AND);
            case OR:
                return new Code(a.at(BIT_OR) + " | " + b.at(BIT_OR + 1), BIT_OR);
            case XOR:
                return new Code(a.at(BIT_XOR) + " ^ " + b.at(BIT_XOR + 1), BIT_XOR);
            default:
                return arithmetic(kind, a, b, p, isConstant(t), constantValue(r));
        }
    }

    Code arithmetic(Tree.Kind kind, Code a, Code b, TypeKind p, boolean constant, Long rightValue) {
        String op, method;
        int prec;
        switch (kind) {
            case PLUS:
                op = "+";
                method = "wrapping_add";
                prec = ADD;
                break;
            case MINUS:
                op = "-";
                method = "wrapping_sub";
                prec = ADD;
                break;
            case MULTIPLY:
                op = "*";
                method = "wrapping_mul";
                prec = MUL;
                break;
            case DIVIDE:
                op = "/";
                method = "wrapping_div";
                prec = MUL;
                break;
            case REMAINDER:
                op = "%";
                method = "wrapping_rem";
                prec = MUL;
                break;
            default:
                throw new UnsupportedOperationException(kind.toString());
        }
        boolean safeDivisor = (kind == Tree.Kind.DIVIDE || kind == Tree.Kind.REMAINDER)
            && rightValue != null && rightValue > 0;
        if (constant && isIntegral(p) && isBareInteger(a) && isBareInteger(b))
            return new Code(receiver(a, p) + " " + op + " " + b.at(prec + 1), prec);
        if (constant || safeDivisor || !isIntegral(p))
            return new Code(a.at(prec) + " " + op + " " + b.at(prec + 1), prec);
        return new Code(receiver(a, p) + "." + method + "(" + b.text + ")", ATOM);
    }

    Code shift(Tree.Kind kind, Code a, TypeKind result, ExpressionTree r) {
        int width = result == TypeKind.LONG ? 64 : 32;
        Long n = constantValue(r);
        boolean inRange = n != null && n >= 0 && n < width;
        Code amount = expr(r, types.get(r).getKind() == TypeKind.LONG ? TypeKind.LONG : TypeKind.INT);
        String type = kindName(result);
        if (kind == Tree.Kind.UNSIGNED_RIGHT_SHIFT) {
            String unsigned = result == TypeKind.LONG ? "u64" : "u32";
            String value = "(" + a.at(CAST) + " as " + unsigned + ")";
            String shifted = inRange ? value + " >> " + amount.at(ADD)
                : value + ".wrapping_shr(" + amount.at(CAST) + " as u32)";
            return new Code("(" + shifted + ") as " + type, CAST);
        }
        String op = kind == Tree.Kind.LEFT_SHIFT ? "<<" : ">>";
        String method = kind == Tree.Kind.LEFT_SHIFT ? "wrapping_shl" : "wrapping_shr";
        if (inRange) {
            String left = receiver(a, result);
            return new Code(left + " " + op + " " + amount.at(ADD), SHIFT);
        }
        return new Code(receiver(a, result) + "." + method + "(" + amount.at(CAST) + " as u32)", ATOM);
    }

    Code unary(UnaryTree t) {
        ExpressionTree e = t.getExpression();
        if (isIncrement(t.getKind())) {
            String v = expr(e, null).text;
            boolean prefix = t.getKind() == Tree.Kind.PREFIX_INCREMENT || t.getKind() == Tree.Kind.PREFIX_DECREMENT;
            return prefix
                ? new Code("{ " + step(t) + "; " + v + " }", ATOM)
                : new Code("{ let t = " + v + "; " + step(t) + "; t }", ATOM);
        }
        TypeKind k = types.get(t).getKind();
        switch (t.getKind()) {
            case UNARY_MINUS: {
                if (unparen(e) instanceof LiteralTree) {
                    Code c = expr(e, k);
                    return c.text.endsWith("::MIN") ? c : new Code("-" + c.at(UNARY), UNARY);
                }
                return new Code(expr(e, k).receiver() + ".wrapping_neg()", ATOM);
            }
            case UNARY_PLUS:
                return expr(e, k);
            case BITWISE_COMPLEMENT:
                return new Code("!" + expr(e, k).at(UNARY), UNARY);
            case LOGICAL_COMPLEMENT:
                return new Code("!" + expr(e, TypeKind.BOOLEAN).at(UNARY), UNARY);
            default:
                throw new UnsupportedOperationException(t.toString());
        }
    }

    void requirePure(ExpressionTree target) {
        new TreeScanner<Void, Void>() {
            @Override
            public Void visitUnary(UnaryTree t, Void v) {
                if (isIncrement(t.getKind()))
                    throw new UnsupportedOperationException("side effect in assignment target " + target);
                return super.visitUnary(t, v);
            }

            @Override
            public Void visitMethodInvocation(MethodInvocationTree t, Void v) {
                throw new UnsupportedOperationException("call in assignment target " + target);
            }
        }.scan(target, null);
    }

    String step(UnaryTree t) {
        ExpressionTree e = t.getExpression();
        requirePure(e);
        String v = expr(e, null).text;
        boolean up = t.getKind() == Tree.Kind.PREFIX_INCREMENT || t.getKind() == Tree.Kind.POSTFIX_INCREMENT;
        return v + " = " + v + (up ? ".wrapping_add(1)" : ".wrapping_sub(1)");
    }

    String compound(CompoundAssignmentTree t) {
        requirePure(t.getVariable());
        TypeKind lk = types.get(t.getVariable()).getKind();
        TypeKind rk = types.get(t.getExpression()).getKind();
        String v = expr(t.getVariable(), null).text;
        Code value;
        Tree.Kind op;
        switch (t.getKind()) {
            case PLUS_ASSIGNMENT:
                op = Tree.Kind.PLUS;
                break;
            case MINUS_ASSIGNMENT:
                op = Tree.Kind.MINUS;
                break;
            case MULTIPLY_ASSIGNMENT:
                op = Tree.Kind.MULTIPLY;
                break;
            case DIVIDE_ASSIGNMENT:
                op = Tree.Kind.DIVIDE;
                break;
            case REMAINDER_ASSIGNMENT:
                op = Tree.Kind.REMAINDER;
                break;
            case AND_ASSIGNMENT:
                return v + " &= " + expr(t.getExpression(), lk).text;
            case OR_ASSIGNMENT:
                return v + " |= " + expr(t.getExpression(), lk).text;
            case XOR_ASSIGNMENT:
                return v + " ^= " + expr(t.getExpression(), lk).text;
            case LEFT_SHIFT_ASSIGNMENT:
            case RIGHT_SHIFT_ASSIGNMENT:
            case UNSIGNED_RIGHT_SHIFT_ASSIGNMENT: {
                Tree.Kind s = t.getKind() == Tree.Kind.LEFT_SHIFT_ASSIGNMENT ? Tree.Kind.LEFT_SHIFT
                    : t.getKind() == Tree.Kind.RIGHT_SHIFT_ASSIGNMENT ? Tree.Kind.RIGHT_SHIFT
                    : Tree.Kind.UNSIGNED_RIGHT_SHIFT;
                return v + " = " + shift(s, expr(t.getVariable(), null), lk, t.getExpression()).text;
            }
            default:
                throw new UnsupportedOperationException(t.toString());
        }
        TypeKind p = promote(lk, rk);
        Code left = expr(t.getVariable(), p);
        value = arithmetic(op, left, expr(t.getExpression(), p), p, false, constantValue(t.getExpression()));
        if (p != lk)
            return v + " = " + value.at(CAST) + " as " + kindName(lk);
        return v + " = " + value.text;
    }
}
