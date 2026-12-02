//! Scroll-time culling shared by every long scrolled page: `cull` replaces off-screen blocks with spacers, `page`
//! stacks sections and applies it. A page calls `page::begin(&scroll, "name")` once per frame before building.
pub mod cull;
pub mod page;
