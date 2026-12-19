use super::{Frame, Vertex};
use objc2_core_foundation::CFRetained;
use objc2_core_video::CVPixelBuffer;
use std::{
    ffi::{CString, c_char, c_void},
    ptr::NonNull,
};

unsafe extern "C" {
    fn az_district_create(source: *const c_char, mesh: *const Vertex, length: usize)
    -> *mut c_void;
    fn az_district_drop(ptr: *mut c_void);
    fn az_district_frame(
        ptr: *mut c_void,
        w: u32,
        h: u32,
        uniforms: *const Frame,
        bytes: usize,
        submit: *mut bool,
        busy: *mut bool,
    ) -> *mut CVPixelBuffer;
}
pub(super) type Surface = CFRetained<CVPixelBuffer>;
pub(super) struct Metal(NonNull<c_void>);
// SAFETY: the Metal queue and CoreVideo cache have no UI-thread affinity.
// Initialization transfers sole ownership to Maps. Only &mut self submits.
unsafe impl Send for Metal {}
impl Metal {
    pub(super) fn new(mesh: &[Vertex]) -> Option<Self> {
        let source = CString::new(concat!(
            include_str!(concat!(env!("OUT_DIR"), "/scene.metal")),
            include_str!("composite.metal")
        ))
        .ok()?;
        // SAFETY: the initializer copies both buffers and returns +1 ownership.
        NonNull::new(unsafe {
            az_district_create(source.as_ptr(), mesh.as_ptr(), size_of_val(mesh))
        })
        .map(Self)
    }
    pub(super) fn draw(
        &mut self,
        [w, h]: [u32; 2],
        frame: &Frame,
        submit: &mut bool,
    ) -> (Option<Surface>, bool) {
        let mut busy = false;
        // SAFETY: all inputs are valid for the call and setBytes copies the
        // uniform block synchronously. The returned surface is retained.
        let result = unsafe {
            az_district_frame(
                self.0.as_ptr(),
                w,
                h,
                frame,
                size_of::<Frame>(),
                submit,
                &mut busy,
            )
        };
        (
            NonNull::new(result).map(|ptr| unsafe { CFRetained::from_raw(ptr) }),
            busy,
        )
    }
}
impl Drop for Metal {
    fn drop(&mut self) {
        // SAFETY: balance the single retain from az_district_create.
        unsafe { az_district_drop(self.0.as_ptr()) }
    }
}
