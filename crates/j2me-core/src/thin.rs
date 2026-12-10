//! `Thin<T>`: an owned, fixed-length slice behind a single pointer. The length lives in front
//! of the elements, so the handle is 8 bytes instead of the 16 of a `Box<[T]>`. Every heap
//! object holds one of these, which keeps the object table small.

use std::alloc::{alloc_zeroed, dealloc, handle_alloc_error, Layout};
use std::marker::PhantomData;
use std::ptr::NonNull;

/// Bytes before the elements: the length (u32), padded so 8-byte elements stay aligned.
const HDR: usize = 8;

/// Shared header of every empty slice (never freed or written).
static EMPTY: u64 = 0;

pub struct Thin<T: Copy> {
    ptr: NonNull<u8>,
    _marker: PhantomData<T>,
}

// SAFETY: Thin<T> owns its elements like Box<[T]> does.
unsafe impl<T: Copy + Send> Send for Thin<T> {}
unsafe impl<T: Copy + Sync> Sync for Thin<T> {}

impl<T: Copy> Thin<T> {
    fn layout(len: usize) -> Layout {
        const { assert!(std::mem::align_of::<T>() <= HDR) };
        let size = std::mem::size_of::<T>().checked_mul(len).and_then(|b| b.checked_add(HDR)).expect("array too large");
        Layout::from_size_align(size, HDR).expect("array too large")
    }

    /// A slice of `len` elements whose bytes are all zero (a valid value for every element type
    /// used in the heap: numbers and `Option<ObjId>`).
    pub fn zeroed(len: usize) -> Thin<T> {
        Self::alloc_with(len, |_| {})
    }

    pub fn from_slice(s: &[T]) -> Thin<T> {
        Self::alloc_with(s.len(), |dst| dst.copy_from_slice(s))
    }

    fn alloc_with(len: usize, init: impl FnOnce(&mut [T])) -> Thin<T> {
        if len == 0 {
            return Thin::default();
        }
        assert!(len <= u32::MAX as usize, "array too large");
        let layout = Self::layout(len);
        // SAFETY: layout has a non-zero size. The memory is zeroed, then the header written; the
        // element slice is in bounds and aligned (HDR is a multiple of T's alignment).
        unsafe {
            let p = alloc_zeroed(layout);
            if p.is_null() {
                handle_alloc_error(layout);
            }
            (p as *mut u32).write(len as u32);
            let t = Thin { ptr: NonNull::new_unchecked(p), _marker: PhantomData };
            init(std::slice::from_raw_parts_mut(p.add(HDR) as *mut T, len));
            t
        }
    }

    /// Element count, from the header (`len()` on the slice gives the same).
    #[inline]
    fn count(&self) -> usize {
        // SAFETY: ptr points at a header (allocated or EMPTY).
        unsafe { *(self.ptr.as_ptr() as *const u32) as usize }
    }
}

impl<T: Copy> Default for Thin<T> {
    fn default() -> Self {
        // SAFETY: EMPTY is a valid zero-length header; it is never written (empty slices give
        // no access to any element) nor freed (Drop skips length 0).
        Thin { ptr: unsafe { NonNull::new_unchecked(&EMPTY as *const u64 as *mut u8) }, _marker: PhantomData }
    }
}

impl<T: Copy> Drop for Thin<T> {
    fn drop(&mut self) {
        let len = self.count();
        if len != 0 {
            // SAFETY: allocated in alloc_with with this layout.
            unsafe { dealloc(self.ptr.as_ptr(), Self::layout(len)) }
        }
    }
}

impl<T: Copy> std::ops::Deref for Thin<T> {
    type Target = [T];
    #[inline]
    fn deref(&self) -> &[T] {
        // SAFETY: len initialized elements follow the header.
        unsafe { std::slice::from_raw_parts(self.ptr.as_ptr().add(HDR) as *const T, self.count()) }
    }
}

impl<T: Copy> std::ops::DerefMut for Thin<T> {
    #[inline]
    fn deref_mut(&mut self) -> &mut [T] {
        let len = self.count();
        // SAFETY: as in deref; we own the elements. For len 0 no element is reachable, so the
        // shared EMPTY header is never written.
        unsafe { std::slice::from_raw_parts_mut(self.ptr.as_ptr().add(HDR) as *mut T, len) }
    }
}

impl<T: Copy> Clone for Thin<T> {
    fn clone(&self) -> Self {
        Thin::from_slice(self)
    }
}

impl<T: Copy + std::fmt::Debug> std::fmt::Debug for Thin<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        (**self).fmt(f)
    }
}

impl<T: Copy + PartialEq> PartialEq for Thin<T> {
    fn eq(&self, other: &Self) -> bool {
        **self == **other
    }
}

impl<T: Copy + Eq> Eq for Thin<T> {}

impl<T: Copy + std::hash::Hash> std::hash::Hash for Thin<T> {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        (**self).hash(state)
    }
}

impl<T: Copy> From<&[T]> for Thin<T> {
    fn from(s: &[T]) -> Self {
        Thin::from_slice(s)
    }
}

impl<T: Copy> From<Vec<T>> for Thin<T> {
    fn from(v: Vec<T>) -> Self {
        Thin::from_slice(&v)
    }
}

impl<T: Copy> From<Box<[T]>> for Thin<T> {
    fn from(v: Box<[T]>) -> Self {
        Thin::from_slice(&v)
    }
}

impl<T: Copy> FromIterator<T> for Thin<T> {
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        let v: Vec<T> = iter.into_iter().collect();
        Thin::from_slice(&v)
    }
}

#[cfg(test)]
mod tests {
    use super::Thin;

    #[test]
    fn roundtrip() {
        let t: Thin<i64> = vec![1, -2, 3].into();
        assert_eq!(&*t, &[1, -2, 3]);
        assert_eq!(std::mem::size_of::<Thin<i64>>(), 8);
        let mut z: Thin<u16> = Thin::zeroed(5);
        z[4] = 9;
        assert_eq!(&*z, &[0, 0, 0, 0, 9]);
        let e: Thin<u8> = Thin::zeroed(0);
        assert!(e.is_empty());
        let c = z.clone();
        assert_eq!(c, z);
        let empty_clone = e.clone();
        assert_eq!(empty_clone.len(), 0);
    }
}
