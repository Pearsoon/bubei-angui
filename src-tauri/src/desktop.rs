fn resize(window: &tauri::WebviewWindow, percent: u32, initial: bool) -> tauri::Result<u32> {
    let mut scale = percent.clamp(75, 150);
    let monitor = window.current_monitor()?;
    if let Some(monitor) = &monitor {
        let area = monitor
            .work_area()
            .size
            .to_logical::<f64>(monitor.scale_factor());
        let max_pct = ((area.height - 48.0) / 8.0)
            .min((area.width - 24.0) / 4.0)
            .floor() as u32;
        scale = scale.min(max_pct.max(1));
    }
    window.set_size(tauri::LogicalSize::new(4 * scale, 8 * scale))?;
    if initial {
        window.center()?;
    } else if let Some(monitor) = monitor {
        // Keep the user's placement; only move the window if it no longer fits.
        let area = monitor.work_area();
        let size = window.outer_size()?;
        let pos = window.outer_position()?;
        let mut target = pos;
        let right = area.position.x + area.size.width.saturating_sub(size.width) as i32;
        let bottom = area.position.y + area.size.height.saturating_sub(size.height) as i32;
        target.x = pos.x.clamp(area.position.x, right);
        target.y = pos.y.clamp(area.position.y, bottom);
        if target != pos {
            window.set_position(target)?;
        }
    }
    Ok(scale)
}

#[tauri::command]
pub fn window_scale(window: tauri::WebviewWindow, percent: u32, initial: bool) -> Result<u32, String> {
    resize(&window, percent, initial).map_err(|e| e.to_string())
}
