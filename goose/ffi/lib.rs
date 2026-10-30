// Example FFI skeleton; not built.
#[link(name="gooseprog")]
unsafe extern "C" {
    pub fn gs_rt_init(/* ... */);
    pub fn goose_main(); // goose programs need gs_rt_init + data stacks
}

// Goose generated functions carry _g suffix and use Goose's data-stack calling convention;
// not plain C scalars for growable arrays. Hence direct Rust extern "C" calls only viable
// for functions with scalar/slice (pointer+count) params, and require runtime init first.
