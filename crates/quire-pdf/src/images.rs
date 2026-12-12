//! Where raster images are drawn on a page, from its content stream: CGPDFScanner tracks
//! the transform through `q`, `Q` and `cm`, and each `Do` of an image XObject marks the
//! unit square under the current transform. Form XObjects are scanned with their /Matrix.
#![allow(deprecated)] // the free-function names of the CGPDF calls; same functions.

use std::ffi::{CStr, c_char, c_void};
use std::ptr::{self, NonNull};

use objc2_core_graphics::*;

/// An affine transform [a b c d e f] as in PDF: x' = a x + c y + e, y' = b x + d y + f.
type Matrix = [f64; 6];

const IDENTITY: Matrix = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
const MAX_DEPTH: usize = 8;

/// `m` then `n`: the PDF product m × n.
fn concat(m: Matrix, n: Matrix) -> Matrix {
    [
        m[0] * n[0] + m[1] * n[2],
        m[0] * n[1] + m[1] * n[3],
        m[2] * n[0] + m[3] * n[2],
        m[2] * n[1] + m[3] * n[3],
        m[4] * n[0] + m[5] * n[2] + n[4],
        m[4] * n[1] + m[5] * n[3] + n[5],
    ]
}

struct Scan {
    ctm: Matrix,
    stack: Vec<Matrix>,
    table: CGPDFOperatorTableRef,
    depth: usize,
    /// Image bounds in PDF user space: (x, y, w, h).
    out: Vec<(f64, f64, f64, f64)>,
}

/// Image bounds in the page's user space (x, y, w, h; y up).
pub fn image_bounds(page: &CGPDFPage) -> Vec<(f64, f64, f64, f64)> {
    let table = CGPDFOperatorTableCreate();
    if table.is_null() {
        return vec![];
    }
    // SAFETY: the callbacks get the `Scan` passed to the scanner, which outlives each scan;
    // every CGPDF object here is owned by the page's document and only read.
    unsafe {
        CGPDFOperatorTableSetCallback(table, c"q".as_ptr(), Some(op_save));
        CGPDFOperatorTableSetCallback(table, c"Q".as_ptr(), Some(op_restore));
        CGPDFOperatorTableSetCallback(table, c"cm".as_ptr(), Some(op_concat));
        CGPDFOperatorTableSetCallback(table, c"Do".as_ptr(), Some(op_do));
        let mut scan = Scan { ctm: IDENTITY, stack: vec![], table, depth: 0, out: vec![] };
        let cs = CGPDFContentStreamCreateWithPage(page);
        if !cs.is_null() {
            run(cs, &mut scan);
            CGPDFContentStreamRelease(cs);
        }
        CGPDFOperatorTableRelease(table);
        scan.out
    }
}

/// Scan one content stream with `scan`.
unsafe fn run(cs: CGPDFContentStreamRef, scan: &mut Scan) {
    // SAFETY: see `image_bounds`.
    unsafe {
        let scanner = CGPDFScannerCreate(cs, scan.table, scan as *mut Scan as *mut c_void);
        if scanner.is_null() {
            return;
        }
        CGPDFScannerScan(scanner);
        CGPDFScannerRelease(scanner);
    }
}

unsafe fn state<'a>(info: *mut c_void) -> &'a mut Scan {
    // SAFETY: `info` is the `Scan` given to CGPDFScannerCreate.
    unsafe { &mut *(info as *mut Scan) }
}

unsafe extern "C-unwind" fn op_save(_s: CGPDFScannerRef, info: *mut c_void) {
    let st = unsafe { state(info) };
    st.stack.push(st.ctm);
}

unsafe extern "C-unwind" fn op_restore(_s: CGPDFScannerRef, info: *mut c_void) {
    let st = unsafe { state(info) };
    if let Some(m) = st.stack.pop() {
        st.ctm = m;
    }
}

unsafe extern "C-unwind" fn op_concat(s: CGPDFScannerRef, info: *mut c_void) {
    let st = unsafe { state(info) };
    let mut m = [0.0; 6];
    // Operands pop last first: f, e, d, c, b, a.
    for slot in m.iter_mut().rev() {
        let mut v: CGPDFReal = 0.0;
        if !unsafe { CGPDFScannerPopNumber(s, &mut v) } {
            return;
        }
        *slot = v as f64;
    }
    st.ctm = concat(m, st.ctm);
}

unsafe extern "C-unwind" fn op_do(s: CGPDFScannerRef, info: *mut c_void) {
    let st = unsafe { state(info) };
    let mut name: *const c_char = ptr::null();
    if !unsafe { CGPDFScannerPopName(s, &mut name) } || name.is_null() {
        return;
    }
    let cs = unsafe { CGPDFScannerGetContentStream(s) };
    let (Some(cat), Some(name)) = (NonNull::new(c"XObject".as_ptr() as *mut c_char), NonNull::new(name as *mut c_char))
    else {
        return;
    };
    let obj = unsafe { CGPDFContentStreamGetResource(cs, cat, name) };
    let mut stream: CGPDFStreamRef = ptr::null_mut();
    if obj.is_null()
        || !unsafe { CGPDFObjectGetValue(obj, CGPDFObjectType::Stream, &mut stream as *mut _ as *mut c_void) }
        || stream.is_null()
    {
        return;
    }
    let dict = unsafe { CGPDFStreamGetDictionary(stream) };
    let Some(subtype) = (unsafe { dict_name(dict, c"Subtype") }) else { return };
    match subtype.to_bytes() {
        b"Image" => {
            let m = st.ctm;
            let corners = [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)]
                .map(|(x, y)| (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]));
            let (xs, ys): (Vec<f64>, Vec<f64>) = corners.into_iter().unzip();
            let (x0, x1) = (xs.iter().cloned().fold(f64::MAX, f64::min), xs.iter().cloned().fold(f64::MIN, f64::max));
            let (y0, y1) = (ys.iter().cloned().fold(f64::MAX, f64::min), ys.iter().cloned().fold(f64::MIN, f64::max));
            if x1 - x0 > 0.5 && y1 - y0 > 0.5 {
                st.out.push((x0, y0, x1 - x0, y1 - y0));
            }
        }
        b"Form" if st.depth < MAX_DEPTH => {
            let matrix = unsafe { dict_matrix(dict) }.unwrap_or(IDENTITY);
            let mut resources: CGPDFDictionaryRef = ptr::null_mut();
            unsafe { CGPDFDictionaryGetDictionary(dict, nn(c"Resources"), &mut resources) };
            let inner = unsafe { CGPDFContentStreamCreateWithStream(stream, resources, cs) };
            if inner.is_null() {
                return;
            }
            let (saved, saved_stack) = (st.ctm, std::mem::take(&mut st.stack));
            st.ctm = concat(matrix, st.ctm);
            st.depth += 1;
            unsafe { run(inner, st) };
            st.depth -= 1;
            st.ctm = saved;
            st.stack = saved_stack;
            unsafe { CGPDFContentStreamRelease(inner) };
        }
        _ => {}
    }
}

fn nn(s: &CStr) -> NonNull<c_char> {
    NonNull::new(s.as_ptr() as *mut c_char).expect("a C string literal is not null")
}

unsafe fn dict_name<'a>(dict: CGPDFDictionaryRef, key: &CStr) -> Option<&'a CStr> {
    let mut v: *const c_char = ptr::null();
    // SAFETY: a read of a live dictionary; the name lives as long as the document.
    (!dict.is_null() && unsafe { CGPDFDictionaryGetName(dict, nn(key), &mut v) } && !v.is_null())
        .then(|| unsafe { CStr::from_ptr(v) })
}

unsafe fn dict_matrix(dict: CGPDFDictionaryRef) -> Option<Matrix> {
    let mut arr: CGPDFArrayRef = ptr::null_mut();
    // SAFETY: reads of a live dictionary and array.
    if !unsafe { CGPDFDictionaryGetArray(dict, nn(c"Matrix"), &mut arr) } || arr.is_null() {
        return None;
    }
    if unsafe { CGPDFArrayGetCount(arr) } != 6 {
        return None;
    }
    let mut m = [0.0; 6];
    for (k, slot) in m.iter_mut().enumerate() {
        let mut v: CGPDFReal = 0.0;
        if !unsafe { CGPDFArrayGetNumber(arr, k, &mut v) } {
            return None;
        }
        *slot = v as f64;
    }
    Some(m)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn concat_applies_the_first_matrix_first() {
        // Scale by 2, then move by (10, 20).
        let m = concat([2.0, 0.0, 0.0, 2.0, 0.0, 0.0], [1.0, 0.0, 0.0, 1.0, 10.0, 20.0]);
        assert_eq!(m, [2.0, 0.0, 0.0, 2.0, 10.0, 20.0]);
        let m = concat([1.0, 0.0, 0.0, 1.0, 10.0, 20.0], [2.0, 0.0, 0.0, 2.0, 0.0, 0.0]);
        assert_eq!(m, [2.0, 0.0, 0.0, 2.0, 20.0, 40.0]);
    }
}
