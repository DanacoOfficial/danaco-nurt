pub async fn fetch() -> u32 {
    1
}

pub unsafe fn raw() {} // SAFETY: the body is empty and touches no memory.

extern "C" fn callback() {}

union Bits {
    int: u32,
    float: f32,
}
