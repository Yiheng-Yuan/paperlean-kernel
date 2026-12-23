//! No host pointer dereferences. One instance per call, one bounded byte channel.
//! The attributes name the only entry points; all memory access is safe Rust.
use std::cell::RefCell;
thread_local! {static BUFFER:RefCell<Vec<u8>>=const {RefCell::new(Vec::new())};}
#[unsafe(no_mangle)]
pub extern "C" fn append(word: u32, n: u32) -> u32 {
    BUFFER.with(|b| {
        let mut data = b.borrow_mut();
        if n > 4 || n == 0 || data.len() + n as usize > crate::LIMIT {
            return 0;
        }
        data.extend_from_slice(&word.to_le_bytes()[..n as usize]);
        1
    })
}
#[unsafe(no_mangle)]
pub extern "C" fn process(op: u32) -> u32 {
    BUFFER.with(|b| {
        let mut data = b.borrow_mut();
        let reply = crate::dispatch(op, &data).to_string().into_bytes();
        *data = reply;
        data.len() as u32
    })
}
#[unsafe(no_mangle)]
pub extern "C" fn read4(offset: u32) -> u32 {
    BUFFER.with(|b| {
        let data = b.borrow();
        let mut word = [0; 4];
        if let Some(slice) = data.get(offset as usize..) {
            let n = slice.len().min(4);
            word[..n].copy_from_slice(&slice[..n]);
        }
        u32::from_le_bytes(word)
    })
}
