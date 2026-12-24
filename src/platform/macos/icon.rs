use crate::audio::Icon;
use objc2::AnyThread;
use objc2_app_kit::{
    NSBitmapImageRep, NSCompositingOperation, NSDeviceRGBColorSpace, NSGraphicsContext, NSWorkspace,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
use std::path::Path;
use std::ptr::null_mut;

pub fn app_icon(bundle: &Path, size: usize) -> Option<Icon> {
    let path = NSString::from_str(bundle.to_str()?);
    let image = NSWorkspace::sharedWorkspace().iconForFile(&path);
    let side = size as isize;
    let bitmap = unsafe {
        NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(),
            null_mut(),
            side,
            side,
            8,
            4,
            true,
            false,
            NSDeviceRGBColorSpace,
            side * 4,
            32,
        )
    }?;
    let context = NSGraphicsContext::graphicsContextWithBitmapImageRep(&bitmap)?;
    NSGraphicsContext::saveGraphicsState_class();
    NSGraphicsContext::setCurrentContext(Some(&context));
    let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(size as f64, size as f64));
    image.drawInRect_fromRect_operation_fraction(
        frame,
        NSRect::ZERO,
        NSCompositingOperation::Copy,
        1.0,
    );
    context.flushGraphics();
    NSGraphicsContext::restoreGraphicsState_class();

    let data = bitmap.bitmapData();
    if data.is_null() {
        return None;
    }
    let rgba = unsafe { std::slice::from_raw_parts(data, size * size * 4) }.to_vec();
    Some(Icon { size, rgba })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draws_an_icon() {
        let icon = app_icon(Path::new("/System/Applications/Calculator.app"), 40).unwrap();
        assert_eq!(icon.rgba.len(), 40 * 40 * 4);
        let center = &icon.rgba[(20 * 40 + 20) * 4..][..4];
        assert_eq!(center[3], 255);
        assert!(icon.rgba.chunks(4).any(|p| p[3] == 0));
    }
}
