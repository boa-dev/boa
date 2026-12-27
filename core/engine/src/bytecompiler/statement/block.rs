use crate::bytecompiler::ByteCompiler;
use boa_ast::statement::Block;

impl ByteCompiler<'_> {
    /// Compile a [`Block`] `boa_ast` node
    pub(crate) fn compile_block(&mut self, block: &Block, use_expr: bool) {
        let scope = self.push_declarative_scope(block.scope());
        self.block_declaration_instantiation(block);

        let has_using = Self::has_sync_using_declarations(block.statement_list());
        self.compile_with_disposal_scope(has_using, use_expr, |this| {
            this.compile_statement_list(block.statement_list(), use_expr, true);
        });

        self.pop_declarative_scope(scope);
    }
}
