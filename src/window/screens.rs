use eframe::egui::Pos2;

#[cfg(target_os = "macos")]
pub fn origins(_: f32) -> Vec<Pos2> {
    use core_graphics::display::CGDisplay;
    CGDisplay::active_displays()
        .unwrap_or_default()
        .into_iter()
        .map(|id| {
            let p = CGDisplay::new(id).bounds().origin;
            Pos2::new(p.x as f32, p.y as f32)
        })
        .collect()
}
#[cfg(windows)]
pub fn origins(scale: f32) -> Vec<Pos2> {
    use windows_sys::Win32::{
        Foundation::{LPARAM, RECT},
        Graphics::Gdi::{EnumDisplayMonitors, HDC, HMONITOR},
    };
    unsafe extern "system" fn collect(_: HMONITOR, _: HDC, rect: *mut RECT, ptr: LPARAM) -> i32 {
        // SAFETY: EnumDisplayMonitors appelle ce rappel de façon synchrone avec un RECT valide.
        let (points, r) = unsafe { (&mut *(ptr as *mut Vec<Pos2>), &*rect) };
        points.push(Pos2::new(r.left as f32, r.top as f32));
        1
    }
    let mut points = Vec::<Pos2>::new();
    // SAFETY: le vecteur reste vivant et exclusivement accessible au rappel pendant l’énumération.
    unsafe {
        EnumDisplayMonitors(
            std::ptr::null_mut(),
            std::ptr::null(),
            Some(collect),
            std::ptr::addr_of_mut!(points) as LPARAM,
        )
    };
    for p in &mut points {
        p.x /= scale;
        p.y /= scale
    }
    points
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn origins(_: f32) -> Vec<Pos2> {
    vec![]
}
