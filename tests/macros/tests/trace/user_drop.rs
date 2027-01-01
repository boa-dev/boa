use boa_gc::{Finalize, Gc, Trace};

#[derive(Trace, Finalize)]
struct Holder {
    child: Gc<'static, u32>,
}

impl Drop for Holder {
    fn drop(&mut self) {
        let _ = *self.child;
    }
}

fn main() {}
