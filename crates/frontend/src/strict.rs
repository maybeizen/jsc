//! Strict-script policy enforcement (`ADR 0002`) and ECMAScript strict-mode
//! early-error checks not performed by `oxc_parser 0.160.0` under
//! `SourceType::script()`.

use std::collections::HashSet;

use njc_diagnostics::{
    CODE_STRICT_EARLY_ERROR, CODE_STRICT_POLICY, Diagnostic, DiagnosticCategory, SourceFile, Span,
    sort_diagnostics,
};
use oxc_ast::ast::{
    Argument, ArrayExpressionElement, ArrowFunctionBody, AssignmentTarget,
    AssignmentTargetMaybeDefault, AssignmentTargetProperty, BindingIdentifier, BindingPattern,
    ChainElement, Class, ClassElement, Expression, ForStatementInit, ForStatementLeft,
    FormalParameters, Function, IdentifierReference, LabelIdentifier, ObjectPropertyKind, Program,
    PropertyKey, SimpleAssignmentTarget, Statement, UnaryOperator,
};
use oxc_span::GetSpan;

use crate::parser::to_njc_span;

/// Validates `ADR 0002` strict-script policy and strict-mode early errors.
pub(crate) fn validate_strict_script(
    source: &SourceFile,
    program: &Program<'_>,
) -> Vec<Diagnostic> {
    if !program.has_use_strict_directive() {
        let span = program.body.first().map_or_else(
            || Span::empty(0),
            |stmt| to_njc_span(stmt.span(), source.len()),
        );
        return vec![
            Diagnostic::error(
                CODE_STRICT_POLICY,
                DiagnosticCategory::StrictPolicy,
                "script is missing a leading \"use strict\"; directive",
            )
            .with_span(source.id(), span)
            .with_help("add `\"use strict\";` as the first directive in the script"),
        ];
    }

    let mut checker = StrictChecker {
        source,
        diags: Vec::new(),
    };
    for directive in &program.directives {
        checker.check_string_literal(
            directive.expression.span,
            directive.expression.raw.as_deref(),
        );
    }
    for stmt in &program.body {
        checker.visit_statement(stmt);
    }
    sort_diagnostics(&mut checker.diags);
    checker.diags
}

struct StrictChecker<'a> {
    source: &'a SourceFile,
    diags: Vec<Diagnostic>,
}

impl<'a> StrictChecker<'a> {
    fn emit_early_error(&mut self, span: oxc_span::Span, message: impl Into<String>) {
        self.diags.push(
            Diagnostic::error(
                CODE_STRICT_EARLY_ERROR,
                DiagnosticCategory::SyntaxError,
                message,
            )
            .with_span(self.source.id(), to_njc_span(span, self.source.len())),
        );
    }

    fn check_ident_reference(&mut self, ident: &IdentifierReference<'_>) {
        if is_strict_reserved_word(&ident.name) {
            self.emit_early_error(
                ident.span,
                format!(
                    "`{}` is a strict-mode reserved word and cannot be used as an identifier",
                    ident.name
                ),
            );
        }
    }

    fn check_label_ident(&mut self, label: &LabelIdentifier<'_>) {
        if is_strict_reserved_word(&label.name) {
            self.emit_early_error(
                label.span,
                format!(
                    "`{}` is a strict-mode reserved word and cannot be used as a label",
                    label.name
                ),
            );
        }
    }

    fn check_binding_ident(&mut self, ident: &BindingIdentifier<'_>) {
        if is_eval_or_arguments(&ident.name) {
            self.emit_early_error(
                ident.span,
                format!("cannot bind `{}` in strict mode", ident.name),
            );
        } else if is_strict_reserved_word(&ident.name) {
            self.emit_early_error(
                ident.span,
                format!(
                    "`{}` is a strict-mode reserved word and cannot be used as a binding identifier",
                    ident.name
                ),
            );
        }
    }

    fn check_assignment_ident(&mut self, ident: &IdentifierReference<'_>) {
        if is_eval_or_arguments(&ident.name) {
            self.emit_early_error(
                ident.span,
                format!("cannot assign to `{}` in strict mode", ident.name),
            );
        } else if is_strict_reserved_word(&ident.name) {
            self.emit_early_error(
                ident.span,
                format!(
                    "`{}` is a strict-mode reserved word and cannot be used as an assignment target",
                    ident.name
                ),
            );
        }
    }

    fn check_string_literal(&mut self, span: oxc_span::Span, raw: Option<&str>) {
        let raw_text = raw.unwrap_or("");
        if has_legacy_octal_or_non_octal_string_escape(raw_text) {
            self.emit_early_error(
                span,
                "octal escape sequences are not allowed in strict mode",
            );
        }
    }

    fn visit_statement(&mut self, stmt: &Statement<'_>) {
        match stmt {
            Statement::BlockStatement(block) => {
                for inner in &block.body {
                    self.visit_statement(inner);
                }
            }
            Statement::BreakStatement(brk) => {
                if let Some(label) = &brk.label {
                    self.check_label_ident(label);
                }
            }
            Statement::ContinueStatement(cont) => {
                if let Some(label) = &cont.label {
                    self.check_label_ident(label);
                }
            }
            Statement::DoWhileStatement(do_while) => {
                self.visit_statement(&do_while.body);
                self.visit_expression(&do_while.test);
            }
            Statement::ExpressionStatement(expr_stmt) => {
                self.visit_expression(&expr_stmt.expression);
            }
            Statement::ForInStatement(for_in) => {
                self.visit_for_left(&for_in.left);
                self.visit_expression(&for_in.right);
                self.visit_statement(&for_in.body);
            }
            Statement::ForOfStatement(for_of) => {
                self.visit_for_left(&for_of.left);
                self.visit_expression(&for_of.right);
                self.visit_statement(&for_of.body);
            }
            Statement::ForStatement(for_stmt) => {
                if let Some(init) = &for_stmt.init {
                    match init {
                        ForStatementInit::VariableDeclaration(decl) => {
                            self.visit_variable_declaration(decl);
                        }
                        _ => self.visit_expression(init.to_expression()),
                    }
                }
                if let Some(test) = &for_stmt.test {
                    self.visit_expression(test);
                }
                if let Some(update) = &for_stmt.update {
                    self.visit_expression(update);
                }
                self.visit_statement(&for_stmt.body);
            }
            Statement::IfStatement(if_stmt) => {
                self.visit_expression(&if_stmt.test);
                self.visit_statement(&if_stmt.consequent);
                if let Some(alt) = &if_stmt.alternate {
                    self.visit_statement(alt);
                }
            }
            Statement::LabeledStatement(labeled) => {
                self.check_label_ident(&labeled.label);
                self.visit_statement(&labeled.body);
            }
            Statement::ReturnStatement(ret) => {
                if let Some(arg) = &ret.argument {
                    self.visit_expression(arg);
                }
            }
            Statement::SwitchStatement(switch) => {
                self.visit_expression(&switch.discriminant);
                for case in &switch.cases {
                    if let Some(test) = &case.test {
                        self.visit_expression(test);
                    }
                    for s in &case.consequent {
                        self.visit_statement(s);
                    }
                }
            }
            Statement::ThrowStatement(throw_stmt) => {
                self.visit_expression(&throw_stmt.argument);
            }
            Statement::TryStatement(try_stmt) => {
                for s in &try_stmt.block.body {
                    self.visit_statement(s);
                }
                if let Some(handler) = &try_stmt.handler {
                    if let Some(param) = &handler.param {
                        self.visit_binding_pattern(&param.pattern);
                    }
                    for s in &handler.body.body {
                        self.visit_statement(s);
                    }
                }
                if let Some(finalizer) = &try_stmt.finalizer {
                    for s in &finalizer.body {
                        self.visit_statement(s);
                    }
                }
            }
            Statement::WhileStatement(while_stmt) => {
                self.visit_expression(&while_stmt.test);
                self.visit_statement(&while_stmt.body);
            }
            Statement::WithStatement(with_stmt) => {
                self.emit_early_error(
                    with_stmt.span,
                    "`with` statements are not allowed in strict mode",
                );
                self.visit_expression(&with_stmt.object);
                self.visit_statement(&with_stmt.body);
            }
            Statement::VariableDeclaration(decl) => self.visit_variable_declaration(decl),
            Statement::FunctionDeclaration(func) => self.visit_function(func),
            Statement::ClassDeclaration(class) => self.visit_class(class),
            _ => {}
        }
    }

    fn visit_for_left(&mut self, left: &ForStatementLeft<'_>) {
        match left {
            ForStatementLeft::VariableDeclaration(decl) => self.visit_variable_declaration(decl),
            _ => self.visit_assignment_target(left.to_assignment_target()),
        }
    }

    fn visit_variable_declaration(&mut self, decl: &oxc_ast::ast::VariableDeclaration<'_>) {
        for declarator in &decl.declarations {
            self.visit_binding_pattern(&declarator.id);
            if let Some(init) = &declarator.init {
                self.visit_expression(init);
            }
        }
    }

    fn visit_function(&mut self, func: &Function<'_>) {
        if let Some(id) = &func.id {
            self.check_binding_ident(id);
        }
        self.visit_formal_parameters(&func.params);
        func.body.iter().for_each(|body| {
            for directive in &body.directives {
                self.check_string_literal(
                    directive.expression.span,
                    directive.expression.raw.as_deref(),
                );
            }
            for stmt in &body.statements {
                self.visit_statement(stmt);
            }
        });
    }

    fn visit_class(&mut self, class: &Class<'_>) {
        if let Some(id) = &class.id {
            self.check_binding_ident(id);
        }
        if let Some(heritage) = &class.heritage {
            self.visit_expression(&heritage.expression);
        }
        for element in &class.body.body {
            match element {
                ClassElement::StaticBlock(block) => {
                    for stmt in &block.body {
                        self.visit_statement(stmt);
                    }
                }
                ClassElement::MethodDefinition(method) => {
                    self.visit_property_key(&method.key);
                    self.visit_function(&method.value);
                }
                ClassElement::PropertyDefinition(prop) => {
                    self.visit_property_key(&prop.key);
                    if let Some(value) = &prop.value {
                        self.visit_expression(value);
                    }
                }
                ClassElement::AccessorProperty(acc) => {
                    self.visit_property_key(&acc.key);
                    if let Some(value) = &acc.value {
                        self.visit_expression(value);
                    }
                }
                ClassElement::TSIndexSignature(_) => {}
            }
        }
    }

    fn visit_formal_parameters(&mut self, params: &FormalParameters<'_>) {
        let mut seen = HashSet::new();
        for param in &params.items {
            self.collect_and_check_param_bindings(&param.pattern, &mut seen);
            if let Some(init) = &param.initializer {
                self.visit_expression(init);
            }
        }
        if let Some(rest) = &params.rest {
            self.collect_and_check_param_bindings(&rest.rest.argument, &mut seen);
        }
    }

    fn collect_and_check_param_bindings<'b>(
        &mut self,
        pattern: &'b BindingPattern<'b>,
        seen: &mut HashSet<&'b str>,
    ) {
        match pattern {
            BindingPattern::BindingIdentifier(ident) => {
                self.check_binding_ident(ident);
                if !seen.insert(ident.name.as_str()) {
                    self.emit_early_error(
                        ident.span,
                        format!(
                            "duplicate parameter name `{}` is not allowed in strict mode",
                            ident.name
                        ),
                    );
                }
            }
            BindingPattern::ObjectPattern(obj) => {
                for prop in &obj.properties {
                    self.visit_property_key(&prop.key);
                    self.collect_and_check_param_bindings(&prop.value, seen);
                }
                if let Some(rest) = &obj.rest {
                    self.collect_and_check_param_bindings(&rest.argument, seen);
                }
            }
            BindingPattern::ArrayPattern(arr) => {
                for elem in arr.elements.iter().flatten() {
                    self.collect_and_check_param_bindings(elem, seen);
                }
                if let Some(rest) = &arr.rest {
                    self.collect_and_check_param_bindings(&rest.argument, seen);
                }
            }
            BindingPattern::AssignmentPattern(assign) => {
                self.collect_and_check_param_bindings(&assign.left, seen);
                self.visit_expression(&assign.right);
            }
        }
    }

    fn visit_binding_pattern(&mut self, pattern: &BindingPattern<'_>) {
        match pattern {
            BindingPattern::BindingIdentifier(ident) => self.check_binding_ident(ident),
            BindingPattern::ObjectPattern(obj) => {
                for prop in &obj.properties {
                    self.visit_property_key(&prop.key);
                    self.visit_binding_pattern(&prop.value);
                }
                if let Some(rest) = &obj.rest {
                    self.visit_binding_pattern(&rest.argument);
                }
            }
            BindingPattern::ArrayPattern(arr) => {
                for elem in arr.elements.iter().flatten() {
                    self.visit_binding_pattern(elem);
                }
                if let Some(rest) = &arr.rest {
                    self.visit_binding_pattern(&rest.argument);
                }
            }
            BindingPattern::AssignmentPattern(assign) => {
                self.visit_binding_pattern(&assign.left);
                self.visit_expression(&assign.right);
            }
        }
    }

    fn visit_assignment_target(&mut self, target: &AssignmentTarget<'_>) {
        match target {
            AssignmentTarget::AssignmentTargetIdentifier(ident) => {
                self.check_assignment_ident(ident);
            }
            AssignmentTarget::ComputedMemberExpression(member) => {
                self.visit_expression(&member.object);
                self.visit_expression(&member.expression);
            }
            AssignmentTarget::StaticMemberExpression(member) => {
                self.visit_expression(&member.object);
            }
            AssignmentTarget::PrivateFieldExpression(member) => {
                self.visit_expression(&member.object);
            }
            AssignmentTarget::ArrayAssignmentTarget(arr) => {
                for elem in arr.elements.iter().flatten() {
                    self.visit_assignment_maybe_default(elem);
                }
                if let Some(rest) = &arr.rest {
                    self.visit_assignment_target(&rest.target);
                }
            }
            AssignmentTarget::ObjectAssignmentTarget(obj) => {
                for prop in &obj.properties {
                    match prop {
                        AssignmentTargetProperty::AssignmentTargetPropertyIdentifier(p) => {
                            self.check_assignment_ident(&p.binding);
                            if let Some(init) = &p.init {
                                self.visit_expression(init);
                            }
                        }
                        AssignmentTargetProperty::AssignmentTargetPropertyProperty(p) => {
                            self.visit_property_key(&p.name);
                            self.visit_assignment_maybe_default(&p.binding);
                        }
                    }
                }
                if let Some(rest) = &obj.rest {
                    self.visit_assignment_target(&rest.target);
                }
            }
            _ => {}
        }
    }

    fn visit_assignment_maybe_default(&mut self, target: &AssignmentTargetMaybeDefault<'_>) {
        match target {
            AssignmentTargetMaybeDefault::AssignmentTargetWithDefault(with_default) => {
                self.visit_assignment_target(&with_default.binding);
                self.visit_expression(&with_default.init);
            }
            _ => self.visit_assignment_target(target.to_assignment_target()),
        }
    }

    fn visit_simple_assignment_target(&mut self, target: &SimpleAssignmentTarget<'_>) {
        match target {
            SimpleAssignmentTarget::AssignmentTargetIdentifier(ident) => {
                self.check_assignment_ident(ident);
            }
            SimpleAssignmentTarget::ComputedMemberExpression(member) => {
                self.visit_expression(&member.object);
                self.visit_expression(&member.expression);
            }
            SimpleAssignmentTarget::StaticMemberExpression(member) => {
                self.visit_expression(&member.object);
            }
            SimpleAssignmentTarget::PrivateFieldExpression(member) => {
                self.visit_expression(&member.object);
            }
            _ => {}
        }
    }

    fn visit_property_key(&mut self, key: &PropertyKey<'_>) {
        if let Some(expr) = key.as_expression() {
            self.visit_expression(expr);
        }
    }

    fn visit_arguments(&mut self, args: &[Argument<'_>]) {
        for arg in args {
            match arg {
                Argument::SpreadElement(spread) => self.visit_expression(&spread.argument),
                _ => self.visit_expression(arg.to_expression()),
            }
        }
    }

    fn visit_expression(&mut self, expr: &Expression<'_>) {
        match expr {
            Expression::NumericLiteral(lit) => {
                let raw = lit.raw.as_deref().unwrap_or("");
                if is_legacy_octal_or_non_octal_number(raw) {
                    self.emit_early_error(
                        lit.span,
                        format!(
                            "legacy octal or non-octal decimal literal `{raw}` is not allowed in strict mode"
                        ),
                    );
                }
            }
            Expression::StringLiteral(lit) => {
                self.check_string_literal(lit.span, lit.raw.as_deref());
            }
            Expression::TemplateLiteral(tpl) => {
                for inner in &tpl.expressions {
                    self.visit_expression(inner);
                }
            }
            Expression::Identifier(ident) => self.check_ident_reference(ident),
            Expression::ArrayExpression(arr) => {
                for elem in &arr.elements {
                    match elem {
                        ArrayExpressionElement::SpreadElement(spread) => {
                            self.visit_expression(&spread.argument);
                        }
                        ArrayExpressionElement::Elision(_) => {}
                        _ => self.visit_expression(elem.to_expression()),
                    }
                }
            }
            Expression::ArrowFunctionExpression(arrow) => {
                self.visit_formal_parameters(&arrow.params);
                match &arrow.body {
                    ArrowFunctionBody::FunctionBody(body) => {
                        for directive in &body.directives {
                            self.check_string_literal(
                                directive.expression.span,
                                directive.expression.raw.as_deref(),
                            );
                        }
                        for stmt in &body.statements {
                            self.visit_statement(stmt);
                        }
                    }
                    _ => self.visit_expression(arrow.body.to_expression()),
                }
            }
            Expression::AssignmentExpression(assign) => {
                self.visit_assignment_target(&assign.left);
                self.visit_expression(&assign.right);
            }
            Expression::AwaitExpression(await_expr) => {
                self.visit_expression(&await_expr.argument);
            }
            Expression::BinaryExpression(bin) => {
                self.visit_expression(&bin.left);
                self.visit_expression(&bin.right);
            }
            Expression::CallExpression(call) => {
                self.visit_expression(&call.callee);
                self.visit_arguments(&call.arguments);
            }
            Expression::ChainExpression(chain) => match &chain.expression {
                ChainElement::CallExpression(call) => {
                    self.visit_expression(&call.callee);
                    self.visit_arguments(&call.arguments);
                }
                ChainElement::ComputedMemberExpression(comp) => {
                    self.visit_expression(&comp.object);
                    self.visit_expression(&comp.expression);
                }
                ChainElement::StaticMemberExpression(stat) => {
                    self.visit_expression(&stat.object);
                }
                ChainElement::PrivateFieldExpression(priv_field) => {
                    self.visit_expression(&priv_field.object);
                }
                ChainElement::TSNonNullExpression(_) => {}
            },
            Expression::ClassExpression(class) => self.visit_class(class),
            Expression::ConditionalExpression(cond) => {
                self.visit_expression(&cond.test);
                self.visit_expression(&cond.consequent);
                self.visit_expression(&cond.alternate);
            }
            Expression::FunctionExpression(func) => self.visit_function(func),
            Expression::ImportExpression(imp) => {
                self.visit_expression(&imp.source);
                if let Some(opt) = &imp.options {
                    self.visit_expression(opt);
                }
            }
            Expression::LogicalExpression(logic) => {
                self.visit_expression(&logic.left);
                self.visit_expression(&logic.right);
            }
            Expression::NewExpression(new_expr) => {
                self.visit_expression(&new_expr.callee);
                self.visit_arguments(&new_expr.arguments);
            }
            Expression::ObjectExpression(obj) => {
                for prop in &obj.properties {
                    match prop {
                        ObjectPropertyKind::ObjectProperty(p) => {
                            self.visit_property_key(&p.key);
                            self.visit_expression(&p.value);
                        }
                        ObjectPropertyKind::SpreadProperty(spread) => {
                            self.visit_expression(&spread.argument);
                        }
                    }
                }
            }
            Expression::ParenthesizedExpression(paren) => {
                self.visit_expression(&paren.expression);
            }
            Expression::SequenceExpression(seq) => {
                for inner in &seq.expressions {
                    self.visit_expression(inner);
                }
            }
            Expression::TaggedTemplateExpression(tagged) => {
                self.visit_expression(&tagged.tag);
                for inner in &tagged.quasi.expressions {
                    self.visit_expression(inner);
                }
            }
            Expression::UnaryExpression(unary) => {
                if unary.operator == UnaryOperator::Delete
                    && let Expression::Identifier(ident) = unary.argument.get_inner_expression()
                {
                    self.emit_early_error(
                        unary.span,
                        format!(
                            "cannot delete unqualified identifier `{}` in strict mode",
                            ident.name
                        ),
                    );
                }
                self.visit_expression(&unary.argument);
            }
            Expression::UpdateExpression(update) => {
                self.visit_simple_assignment_target(&update.argument);
            }
            Expression::YieldExpression(yield_expr) => {
                if let Some(arg) = &yield_expr.argument {
                    self.visit_expression(arg);
                }
            }
            Expression::PrivateInExpression(priv_in) => {
                self.visit_expression(&priv_in.right);
            }
            Expression::ComputedMemberExpression(comp) => {
                self.visit_expression(&comp.object);
                self.visit_expression(&comp.expression);
            }
            Expression::StaticMemberExpression(stat) => {
                self.visit_expression(&stat.object);
            }
            Expression::PrivateFieldExpression(priv_field) => {
                self.visit_expression(&priv_field.object);
            }
            _ => {}
        }
    }
}

fn is_eval_or_arguments(name: &str) -> bool {
    matches!(name, "eval" | "arguments")
}

fn is_strict_reserved_word(name: &str) -> bool {
    matches!(
        name,
        "implements"
            | "interface"
            | "let"
            | "package"
            | "private"
            | "protected"
            | "public"
            | "static"
            | "yield"
    )
}

fn is_legacy_octal_or_non_octal_number(raw: &str) -> bool {
    let bytes = raw.as_bytes();
    bytes.len() >= 2 && bytes[0] == b'0' && bytes[1].is_ascii_digit()
}

fn has_legacy_octal_or_non_octal_string_escape(raw: &str) -> bool {
    let bytes = raw.as_bytes();
    let mut i = 0;
    while i + 1 < bytes.len() {
        if bytes[i] == b'\\' {
            match bytes[i + 1] {
                b'1'..=b'9' => return true,
                b'0' if bytes.get(i + 2).is_some_and(u8::is_ascii_digit) => return true,
                _ => i += 2,
            }
        } else {
            i += 1;
        }
    }
    false
}

#[cfg(test)]
#[path = "../tests/unit/strict.rs"]
mod tests;
