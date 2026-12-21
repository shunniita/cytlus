use super::{CExpr, CExprContext, CExprForm, CodeGenerator, c_return_type};
use crate::ast::Expression;
use crate::diagnostic::Span;
use crate::types::{BodyId, ResolvedType};
use crate::types::{BodyOwner, CallTarget, TempKey};

impl CodeGenerator<'_> {
    pub(super) fn body_context(&self) -> BodyId {
        self.current_body
            .expect("expression belongs to an emitted body")
    }

    pub(super) fn try_body_temp(&self, key: TempKey) -> Option<&str> {
        match self.body_context() {
            BodyId::Literal { .. } => self
                .names
                .closures
                .body(self.body_context())
                .temp_sites
                .iter()
                .find(|(candidate, _)| *candidate == key)
                .map(|(_, name)| name.as_str()),
            BodyId::Function(BodyOwner::Concrete(id)) => self.names.try_temp_in(id, key),
            _ => unreachable!(),
        }
    }

    pub(super) fn body_return(&self) -> (&str, &ResolvedType) {
        let body = self.body_context();
        match body {
            BodyId::Function(BodyOwner::Concrete(id)) => (
                self.names.return_name(id),
                &self.validated.function_signature(id).return_type,
            ),
            BodyId::Literal { .. } => {
                let ResolvedType::Function { return_type, .. } = self
                    .validated
                    .body_analysis(body)
                    .unwrap()
                    .signature
                    .as_ref()
                    .unwrap()
                else {
                    unreachable!()
                };
                (&self.names.closures.body(body).return_name, return_type)
            }
            _ => unreachable!(),
        }
    }

    fn captured_declaration(&self, declaration: Span) -> Option<String> {
        let body = self.body_context();
        let BodyId::Literal { .. } = body else {
            return None;
        };
        let index = self
            .validated
            .body_analysis(body)
            .unwrap()
            .captures
            .iter()
            .position(|capture| capture.source.declaration == declaration)?;
        let names = self.names.closures.body(body);
        let environment = names.environment.as_ref().unwrap();
        Some(format!(
            "((const {} *){})->{}",
            environment.ty, names.env_parameter, environment.fields[index]
        ))
    }

    pub(super) fn capture_use(&self, usage: Span) -> Option<String> {
        let facts = self.validated.body_analysis(self.body_context())?;
        let capture = facts
            .captures
            .iter()
            .find(|capture| capture.uses.contains(&usage))?;
        self.captured_declaration(capture.source.declaration)
    }

    fn capture_source(&self, capture: &crate::types::ClosureCapture, child: BodyId) -> String {
        if let Some(field) = self.captured_declaration(capture.from.declaration) {
            return field;
        }
        for role in [
            crate::types::TempRole::MatchBinding,
            crate::types::TempRole::ForEachBinding,
        ] {
            if let Some(temp) = self.try_body_temp(TempKey {
                owner: capture.from.declaration,
                role,
                ordinal: 0,
            }) {
                return temp.to_string();
            }
        }
        let mut bodies = vec![child];
        while let Some(body) = bodies.pop() {
            let (_, block) = self.validated.body_ast(body);
            for expression in crate::semantic::body_expressions(block) {
                if let Expression::Identifier(identifier) = expression
                    && capture.uses.contains(&identifier.token.span)
                {
                    return self
                        .names
                        .c_name(
                            &identifier.value,
                            crate::creserved::NamePosition::BlockScope,
                        )
                        .to_string();
                }
            }
            bodies.extend(
                self.validated
                    .body_analysis(body)
                    .unwrap()
                    .children
                    .iter()
                    .map(|(_, id)| *id),
            );
        }
        unreachable!("capture has a resolved identifier use")
    }

    pub(super) fn render_closure_creation(&self, site: Span) -> CExpr {
        self.record_plan(site, crate::types::EvaluationPlanKind::ClosureCreation);
        let creation = self
            .validated
            .closure_creation_at(self.body_context(), site)
            .expect("literal has creation plan");
        let names = self.names.closures.body(creation.child);
        let signature = self.names.closures.signature(&creation.signature);
        let mut prefix = Vec::new();
        let environment = if let Some(environment) = &names.environment {
            for (capture, field) in creation.captures.iter().zip(&environment.fields) {
                prefix.push(format!(
                    "{}.{} = {}",
                    environment.storage,
                    field,
                    self.capture_source(capture, creation.child)
                ));
            }
            format!("&{}", environment.storage)
        } else {
            "0".to_string()
        };
        prefix.push(format!(
            "({}){{ .{} = {}, .{} = {} }}",
            signature.ty, signature.call, names.helper, signature.env, environment
        ));
        CExpr {
            text: prefix.join(", "),
            form: if prefix.len() == 1 {
                CExprForm::Postfix
            } else {
                CExprForm::Comma
            },
        }
    }

    pub(super) fn render_closure_call(
        &self,
        site: Span,
        callee: &Expression,
        arguments: &[Expression],
        replacements: &[(Span, CExpr)],
    ) -> Option<CExpr> {
        let facts = self.validated.body_analysis(self.body_context())?;
        let (_, CallTarget::Callable { signature, .. }) = facts
            .calls
            .iter()
            .find(|(candidate, _)| *candidate == site)?
        else {
            return None;
        };
        let names = self.names.closures.signature(signature);
        let callee =
            self.expression_in_with(callee, CExprContext::AssignmentValue, replacements, true);
        let mut args = vec![format!("{callee}.{}", names.env)];
        args.extend(arguments.iter().map(|arg| {
            self.expression_in_with(arg, CExprContext::AssignmentValue, replacements, true)
        }));
        Some(CExpr {
            text: format!("{callee}.{}({})", names.call, args.join(", ")),
            form: CExprForm::Postfix,
        })
    }

    pub(super) fn generate_closure_bodies(&mut self) {
        let bodies: Vec<_> = self
            .names
            .closures
            .bodies
            .iter()
            .map(|names| names.body)
            .collect();
        for body in bodies {
            assert!(
                self.defer_frames.is_empty(),
                "helper starts an independent cleanup scope"
            );
            self.current_body = Some(body);
            self.next_loop_id = 0;
            let names = self.names.closures.body(body);
            let (parameters, block) = self.validated.body_ast(body);
            let ResolvedType::Function {
                parameters: types,
                return_type,
            } = self
                .validated
                .body_analysis(body)
                .unwrap()
                .signature
                .as_ref()
                .unwrap()
            else {
                unreachable!()
            };
            let mut params = vec![format!("const void *{}", names.env_parameter)];
            params.extend(parameters.iter().zip(types).map(|(parameter, ty)| {
                self.c_decl(
                    ty,
                    self.names.c_name(
                        &parameter
                            .binding_name()
                            .expect("validated literal parameter")
                            .value,
                        crate::creserved::NamePosition::BlockScope,
                    ),
                )
            }));
            let header = format!(
                "static {} {}({}) {{",
                c_return_type(return_type, |ty| self.c_type(ty)),
                names.helper,
                params.join(", ")
            );
            let temps = self.temp_declarations(
                names.temps.iter(),
                names
                    .temp_sites
                    .iter()
                    .map(|(key, name)| (key, name.as_str())),
            );
            let unused = names
                .environment
                .is_none()
                .then(|| format!("(void){};", names.env_parameter));
            self.emit(&header);
            self.indent_level += 1;
            if let Some(unused) = unused {
                self.emit(&unused);
            }
            self.generate_closure_storage(body);
            for temp in temps {
                self.emit(&format!("{temp};"));
            }
            self.indent_level -= 1;
            self.emit_function_body(block);
            self.emit("}");
            self.emit("");
            self.current_body = None;
        }
    }

    pub(super) fn generate_closure_types(&mut self) {
        let mut declarations = Vec::new();
        for names in &self.names.closures.signatures {
            let ResolvedType::Function {
                parameters,
                return_type,
            } = &names.signature
            else {
                unreachable!("callable descriptor has a function signature")
            };
            let mut params = vec!["const void *".to_string()];
            params.extend(parameters.iter().map(|ty| self.c_type(ty)));
            declarations.push(format!(
                "typedef struct {} {{\n    {} (*{})({});\n    const void *{};\n}} {};\n",
                names.ty,
                c_return_type(return_type, |ty| self.c_type(ty)),
                names.call,
                params.join(", "),
                names.env,
                names.ty,
            ));
        }
        for names in &self.names.closures.bodies {
            let Some(environment) = &names.environment else {
                continue;
            };
            let facts = self
                .validated
                .body_analysis(names.body)
                .expect("kept literal has analysis");
            let fields: Vec<_> = facts
                .captures
                .iter()
                .zip(&environment.fields)
                .map(|(capture, name)| format!("    {};", self.c_decl(&capture.ty, name)))
                .collect();
            declarations.push(format!(
                "typedef struct {} {{\n{}\n}} {};\n",
                environment.ty,
                fields.join("\n"),
                environment.ty
            ));
        }
        self.emit_helper_section("// Callable Types", &declarations);
    }

    pub(super) fn generate_closure_prototypes(&mut self) {
        let declarations: Vec<_> = self
            .names
            .closures
            .bodies
            .iter()
            .map(|names| {
                let facts = self
                    .validated
                    .body_analysis(names.body)
                    .expect("kept literal has analysis");
                let ResolvedType::Function {
                    parameters,
                    return_type,
                } = facts.signature.as_ref().expect("literal has signature")
                else {
                    unreachable!("literal has a function signature")
                };
                let mut params = vec![format!("const void *{}", names.env_parameter)];
                params.extend(parameters.iter().map(|ty| self.c_type(ty)));
                format!(
                    "static {} {}({});",
                    c_return_type(return_type, |ty| self.c_type(ty)),
                    names.helper,
                    params.join(", ")
                )
            })
            .collect();
        self.emit_helper_section("// Closure Prototypes", &declarations);
    }

    pub(super) fn generate_closure_storage(&mut self, body: BodyId) {
        let declarations: Vec<_> = self
            .names
            .closures
            .bodies
            .iter()
            .filter(|names| {
                self.validated
                    .body_analysis(names.body)
                    .and_then(|facts| facts.parent)
                    == Some(body)
            })
            .filter_map(|names| names.environment.as_ref())
            .map(|environment| format!("{} {};", environment.ty, environment.storage))
            .collect();
        for declaration in declarations {
            self.emit(&declaration);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use crate::types::BodyId;
    use crate::{lexer::Lexer, parser::Parser, validated::analyze_program};

    #[test]
    fn closure_execution_snapshot_generates_complete_c() {
        let source = "fn count(f:fn(i32)->bool,x:i32)->i32 {let mut n=0;if f(x){n=n+1;}if f(x+2){n=n+1;}return n;} fn main()->i32 {let mut limit=3;let above=fn(x:i32)->bool{return x>limit;};limit=9;return 10*count(above,5)+limit;}";
        let program = parse(source);
        let validated = analyze_program(&program, None, None).unwrap();
        for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
            let c = CodeGenerator::with_profile(&validated, profile).generate();
            let dir = std::path::Path::new("target/nc10-generated");
            std::fs::create_dir_all(dir).unwrap();
            std::fs::write(dir.join(format!("snapshot-{profile:?}.c")), c).unwrap();
        }
    }

    #[test]
    fn closure_execution_fixtures_generate_complete_c() {
        use crate::modules::{InMemoryModuleSource, load_for_compilation};
        let root = std::path::Path::new("tests/nonescaping_closures/runtime");
        let output = std::path::Path::new("target/nc10-generated");
        std::fs::create_dir_all(output).unwrap();
        let mut cases: Vec<_> = std::fs::read_dir(root)
            .unwrap()
            .map(Result::unwrap)
            .filter(|entry| entry.file_type().unwrap().is_dir())
            .collect();
        cases.sort_by_key(|entry| entry.file_name());
        for case in cases {
            let mut source = InMemoryModuleSource::new();
            for file in std::fs::read_dir(case.path()).unwrap().map(Result::unwrap) {
                if file
                    .path()
                    .extension()
                    .is_some_and(|extension| extension == "cyt")
                {
                    source.add_file(
                        file.file_name().to_str().unwrap(),
                        std::fs::read_to_string(file.path()).unwrap(),
                    );
                }
            }
            let (loaded, _) = load_for_compilation("root.cyt", &source).unwrap();
            let validated = analyze_program(&loaded.program, None, None).unwrap();
            for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
                let c = CodeGenerator::with_profile(&validated, profile).generate();
                let selected = KeepSet::compute(&validated);
                assert_eq!(
                    c,
                    CodeGenerator::with_profile(&validated, profile)
                        .with_keep_set(selected)
                        .generate()
                );
                std::fs::write(
                    output.join(format!(
                        "{}-{profile:?}.c",
                        case.file_name().to_str().unwrap()
                    )),
                    c,
                )
                .unwrap();
            }
        }
    }

    fn parse(source: &str) -> crate::ast::Program {
        let mut parser = Parser::new(Lexer::new(source.into()));
        let program = parser.parse_program();
        assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
        program
    }

    fn write_declarations(generator: &mut CodeGenerator<'_>, name: &str) -> String {
        generator.generate_declarations();
        let c = generator.output.join("\n");
        let mut prelude = String::new();
        for header in creserved::HEADERS {
            if generator.profile == TargetProfile::Hosted || header.freestanding {
                prelude.push_str(header.spelling);
                prelude.push('\n');
            }
        }
        for typedef in creserved::TYPEDEFS {
            prelude.push_str(&format!("typedef {} {};\n", typedef.source, typedef.alias));
        }
        let dir = std::path::Path::new("target/nc9-declarations");
        std::fs::create_dir_all(dir).unwrap();
        let profile = if generator.profile == TargetProfile::Hosted {
            "hosted"
        } else {
            "freestanding"
        };
        let declarations = std::mem::take(&mut generator.output);
        let parents: std::collections::HashSet<_> = generator
            .names
            .closures
            .bodies
            .iter()
            .map(|names| {
                generator
                    .validated
                    .body_analysis(names.body)
                    .unwrap()
                    .parent
                    .unwrap()
            })
            .collect();
        let mut parents: Vec<_> = parents.into_iter().collect();
        parents.sort_by_key(|body| match body {
            BodyId::Function(owner) => (owner_id(*owner), 0, 0),
            BodyId::Literal { owner, site } => (owner_id(*owner), site.start + 1, site.end),
        });
        for (index, parent) in parents.into_iter().enumerate() {
            generator.emit(&format!("void task9_storage_{index}(void) {{"));
            generator.generate_closure_storage(parent);
            generator.emit("}");
        }
        let storage = generator.output.join("\n");
        generator.output = declarations;
        std::fs::write(
            dir.join(format!("{name}-{profile}.c")),
            format!("{prelude}\n{c}\n{storage}\n"),
        )
        .unwrap();
        c
    }

    fn owner_id(owner: crate::types::BodyOwner) -> usize {
        match owner {
            crate::types::BodyOwner::Concrete(id) => id.0,
            crate::types::BodyOwner::Declaration(_) => unreachable!(),
        }
    }

    #[test]
    fn closure_declarations_empty_environment_and_aggregate_returns_are_standard_c() {
        let program = parse(
            "fn receive(f:fn([i16;3])->([i32;5],bool)) {} fn main()->i32 { receive(fn(xs:[i16;3])->([i32;5],bool) {return ([0,0,0,0,0],true);}); let f=fn()->Unit {}; let g=fn(xs:[i32;2])->[i32;2] {return xs;}; f(); return 0; }",
        );
        let validated = analyze_program(&program, None, None).unwrap();
        for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
            let mut g = CodeGenerator::with_profile(&validated, profile);
            let c = write_declarations(&mut g, "empty-array");
            assert_eq!(g.names.closures.signatures.len(), 3);
            assert_eq!(g.names.closures.bodies.len(), 3);
            assert!(
                g.names
                    .closures
                    .bodies
                    .iter()
                    .all(|names| names.environment.is_none())
            );
            assert!(c.contains("static void "));
            assert!(!c.contains("cytlus_closure_env_"));
            assert_eq!(c.matches("const void *").count(), 9);
        }
    }

    #[test]
    fn closure_declarations_own_storage_per_literal_and_concrete_body() {
        let program = parse(
            "fn make<T>(v:T)->T { let x=2; let outer=fn()->i32 { let inner=fn()->i32 {return x;}; return inner(); }; let n=outer(); return v; } fn main()->i32 { let a=make::<i32>(1); let b=make::<bool>(true); return a; }",
        );
        let validated = analyze_program(&program, None, None).unwrap();
        let mut g = CodeGenerator::new(&validated);
        assert_eq!(g.names.closures.signatures.len(), 1);
        assert_eq!(g.names.closures.bodies.len(), 4);
        let mut occupied = std::collections::HashSet::new();
        for names in &g.names.closures.bodies {
            let environment = names.environment.as_ref().unwrap();
            for name in [&names.helper, &environment.ty, &environment.storage] {
                assert!(occupied.insert(name));
            }
            let facts = validated.body_analysis(names.body).unwrap();
            let body = validated.body_semantics(facts.parent.unwrap()).unwrap();
            assert!(
                !body
                    .evaluation_temp_requests()
                    .iter()
                    .any(|request| request.key.owner
                        == match names.body {
                            BodyId::Literal { site, .. } => site,
                            _ => unreachable!(),
                        })
            );
        }
        let c = write_declarations(&mut g, "instances");
        for names in &g.names.closures.bodies {
            assert_eq!(
                c.matches(&format!("static i32 {}(", names.helper)).count(),
                1
            );
        }
        let parents: std::collections::HashSet<_> = g
            .names
            .closures
            .bodies
            .iter()
            .map(|names| validated.body_analysis(names.body).unwrap().parent.unwrap())
            .collect();
        for parent in parents {
            g.output.clear();
            g.generate_closure_storage(parent);
            let emitted = g.output.join("\n");
            for names in &g.names.closures.bodies {
                let environment = names.environment.as_ref().unwrap();
                assert_eq!(
                    emitted.contains(&format!("{};", environment.storage)),
                    validated.body_analysis(names.body).unwrap().parent == Some(parent)
                );
            }
        }
    }

    #[test]
    fn closure_declarations_keep_nominal_signatures_separate_and_drop_unused_modules() {
        use crate::modules::{InMemoryModuleSource, load_for_compilation};
        let mut files = InMemoryModuleSource::new();
        files.add_file("root.cyt", "import left; import right; import unused; fn main()->i32 {return left.run()+right.run();}");
        let module = "pub struct Mark {n:i32} fn relay(f:fn(Mark)->Mark,p:Mark)->Mark{return f(p);} pub fn run()->i32 {let k=3;let f=fn(p:Mark)->Mark {return Mark{n:p.n+k};};return relay(f,Mark{n:2}).n;}";
        for name in ["left", "right", "unused"] {
            files.add_file(&format!("{name}.cyt"), module);
        }
        let (loaded, _) = load_for_compilation("root.cyt", &files).unwrap();
        let validated = analyze_program(&loaded.program, None, None).unwrap();
        for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
            let mut g = CodeGenerator::with_profile(&validated, profile);
            assert_eq!(g.names.closures.signatures.len(), 2);
            assert_eq!(g.names.closures.bodies.len(), 2);
            let c = write_declarations(&mut g, "nominal");
            assert_eq!(c.matches("(*").count(), 2);
            let selected = KeepSet::compute(&validated);
            let mut explicit =
                CodeGenerator::with_profile(&validated, profile).with_keep_set(selected);
            assert_eq!(c, write_declarations(&mut explicit, "nominal-selected"));
        }
    }

    #[test]
    fn closure_declarations_reserve_literal_names_against_c_symbols_and_typedefs() {
        use crate::modules::{InMemoryModuleSource, load_for_compilation};
        let mut files = InMemoryModuleSource::new();
        files.add_file("root.cyt", "import types; extern \"C\" fn cytlus_closure_0(); #[export] fn cytlus_closure_env_0() {} fn send(cb:fn(i32,types.Payload)->types.Payload,p:types.Payload)->types.Payload{return cb(3,p);} fn main()->i32 {let cytlus_closure_storage_0=4;let f=fn(Payload:i32,env:types.Payload)->types.Payload {cytlus_closure_0();let call=cytlus_closure_storage_0;return env;};let p=types.Payload{n:9};return send(f,p).n;}");
        files.add_file("types.cyt", "#[repr(C)] pub struct Payload {n:i32}");
        let (loaded, _) = load_for_compilation("root.cyt", &files).unwrap();
        let validated = analyze_program(&loaded.program, None, None).unwrap();
        let mut g = CodeGenerator::new(&validated);
        let names = &g.names.closures.bodies[0];
        assert_ne!(names.helper, "cytlus_closure_0");
        let env = names.environment.as_ref().unwrap();
        assert_ne!(env.ty, "cytlus_closure_env_0");
        assert_ne!(env.storage, "cytlus_closure_storage_0");
        assert_ne!(
            g.names.c_name("Payload", NamePosition::BlockScope),
            "Payload"
        );
        write_declarations(&mut g, "collisions");
    }

    #[test]
    fn closure_declarations_aggregate_environments_use_complete_value_types() {
        use crate::modules::{InMemoryModuleSource, load_for_compilation};
        let mut files = InMemoryModuleSource::new();
        files.add_file(
            "root.cyt",
            include_str!("../../tests/nonescaping_closures/evaluation/aggregate.cyt"),
        );
        files.add_file(
            "lib.cyt",
            include_str!("../../tests/nonescaping_closures/evaluation/lib.cyt"),
        );
        let (loaded, _) = load_for_compilation("root.cyt", &files).unwrap();
        let validated = analyze_program(&loaded.program, None, None).unwrap();
        for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
            let mut g = CodeGenerator::with_profile(&validated, profile);
            assert_eq!(g.names.closures.signatures.len(), 1);
            assert_eq!(g.names.closures.bodies.len(), 2);
            let c = write_declarations(&mut g, "aggregate");
            for names in &g.names.closures.bodies {
                let env = names.environment.as_ref().unwrap();
                assert_eq!(env.fields.len(), 3);
                let facts = validated.body_analysis(names.body).unwrap();
                for capture in &facts.captures {
                    let ty = crate::codegen::c_base_type(&capture.ty, &validated, &g.names);
                    assert!(
                        c.find(&format!("}} {ty};")).unwrap()
                            < c.find(&format!("}} {};", env.ty)).unwrap()
                    );
                }
            }
        }
    }

    #[test]
    fn closure_declarations_define_aggregates_used_only_by_signature() {
        let program = parse("fn main(f: fn([i16;3])->([i32;5], bool)) {}");
        let validated = analyze_program(&program, None, None).unwrap();
        let mut generator = CodeGenerator::with_profile(&validated, TargetProfile::Freestanding);
        generator.generate_declarations();
        let c = generator.output.join("\n");
        assert_eq!(c.matches("(*").count(), 1, "{c}");
        assert_eq!(c.matches("typedef struct").count(), 4, "{c}");
        assert!(c.find("[5]").unwrap() < c.find("(*").unwrap());
        assert!(c.find("[3]").unwrap() < c.find("(*").unwrap());
        assert!(c.contains("void main(cytlus_callable_0 f);"), "{c}");
    }

    #[test]
    fn closure_declarations_keep_literal_and_receiver() {
        let program = parse(
            "fn receive(f: fn([i16;3])->([i32;5], bool)) {} fn main() { receive(fn(xs: [i16;3]) -> ([i32;5], bool) { return ([0, 0, 0, 0, 0], true); }); }",
        );
        let validated = analyze_program(&program, None, None).unwrap();
        let mut generator = CodeGenerator::new(&validated);
        generator.generate_declarations();
        let c = generator.output.join("\n");
        assert_eq!(c.matches("(*").count(), 1, "{c}");
        assert_eq!(c.matches("typedef struct").count(), 4, "{c}");
        assert!(c.find("[5]").unwrap() < c.find("(*").unwrap());
        assert!(c.find("[3]").unwrap() < c.find("(*").unwrap());
        // `receive` is only kept through a call that needs a literal, so exactly one helper
        // beyond the static `receive` itself must appear.
        assert!(
            c.contains("static void receive(cytlus_callable_0 f);"),
            "{c}"
        );
        assert_eq!(c.matches("static ").count(), 2, "{c}");
    }

    #[test]
    fn closure_declarations_share_signature_and_define_captures_before_prototypes() {
        let source = "struct Packet { cells: [i32; 2] } fn route(f: fn(Packet) -> Packet, p: Packet) -> Packet { return f(p); } fn main() -> i32 { let p = Packet { cells: [2, 3] }; let a = fn(q: Packet) -> Packet { return p; }; let b = fn(q: Packet) -> Packet { return p; }; return route(a, route(b, p)).cells[0]; }";
        let mut parser = Parser::new(Lexer::new(source.into()));
        let program = parser.parse_program();
        assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
        let validated = analyze_program(&program, None, None).unwrap();
        let mut generator = CodeGenerator::new(&validated);
        generator.generate_declarations();
        let c = generator.output.join("\n");
        assert_eq!(c.matches("(*").count(), 1, "{c}");
        assert_eq!(c.matches("const void *").count(), 4, "{c}");
        assert!(c.find("} Packet;").unwrap() < c.find("(*").unwrap());
        assert!(c.find("(*").unwrap() < c.find("static Packet").unwrap());
    }
}
