use core::cell::UnsafeCell;

/// Single-hart kernel interior-mutability wrapper.
/// All kernel code runs on hart 0 with M-mode interrupts disabled during trap handling.
pub struct KernelCell<T> {
    inner: UnsafeCell<T>,
}

unsafe impl<T> Sync for KernelCell<T> {}

impl<T> KernelCell<T> {
    pub const fn new(val: T) -> Self {
        Self {
            inner: UnsafeCell::new(val),
        }
    }

    #[inline]
    pub fn get_mut(&self) -> &mut T {
        unsafe { &mut *self.inner.get() }
    }

    #[inline]
    pub fn get(&self) -> &T {
        unsafe { &*self.inner.get() }
    }
}
