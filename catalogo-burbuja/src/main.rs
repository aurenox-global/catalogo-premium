#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Burbuja flotante de Catálogo Premium.
//! Muestra un contador de dispositivos conectados cuando la app está minimizada o cerrada.
//! Proceso ligero: Win32 puro, sin egui, sin GPU y con temporizador de 1 s.

#[cfg(not(target_os = "windows"))]
fn main() {}

#[cfg(target_os = "windows")]
fn main() {
    win::ejecutar();
}

#[cfg(target_os = "windows")]
mod win {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicUsize, Ordering};
    use std::sync::OnceLock;

    type HWND = isize;
    type HINSTANCE = isize;
    type HANDLE = isize;
    type HDC = isize;
    type HBRUSH = isize;
    type HPEN = isize;
    type HFONT = isize;
    type HMENU = isize;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct GUID {
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
    }

    #[repr(C)]
    struct RECT {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[repr(C)]
    struct POINT {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    struct PAINTSTRUCT {
        hdc: HDC,
        f_erase: i32,
        rc_paint: RECT,
        f_restore: i32,
        f_inc_update: i32,
        rgb_reserved: [u8; 32],
    }

    #[repr(C)]
    struct WNDCLASSW {
        style: u32,
        lpfn_wnd_proc: Option<unsafe extern "system" fn(HWND, u32, usize, isize) -> isize>,
        cb_cls_extra: i32,
        cb_wnd_extra: i32,
        h_instance: HINSTANCE,
        h_icon: isize,
        h_cursor: isize,
        h_br_background: HBRUSH,
        lpsz_menu_name: *const u16,
        lpsz_class_name: *const u16,
    }

    #[repr(C)]
    struct MSG {
        hwnd: HWND,
        message: u32,
        w_param: usize,
        l_param: isize,
        time: u32,
        pt: POINT,
    }

    #[repr(C)]
    struct DevBroadcastDeviceinterface {
        dbcc_size: u32,
        dbcc_devicetype: u32,
        dbcc_reserved: u32,
        dbcc_classguid: GUID,
        dbcc_name: [u16; 1],
    }

    #[repr(C)]
    struct SpDevinfoData {
        cb_size: u32,
        class_guid: GUID,
        dev_inst: u32,
        reserved: usize,
    }

    #[repr(C)]
    struct SpDeviceInterfaceData {
        cb_size: u32,
        interface_class_guid: GUID,
        flags: u32,
        reserved: usize,
    }

    const GUID_USB_DEVICE: GUID = GUID {
        data1: 0xA5DC_BF10,
        data2: 0x6530,
        data3: 0x11D2,
        data4: [0x90, 0x1F, 0x00, 0xC0, 0x4F, 0xB9, 0x51, 0xED],
    };
    const GUID_WPD: GUID = GUID {
        data1: 0xE632_7CAD,
        data2: 0xDCEC,
        data3: 0x4949,
        data4: [0xAE, 0x8A, 0x99, 0x1E, 0x97, 0x6A, 0x79, 0xD2],
    };

    const WM_CREATE: u32 = 0x0001;
    const WM_DESTROY: u32 = 0x0002;
    const WM_PAINT: u32 = 0x000F;
    const WM_CLOSE: u32 = 0x0010;
    const WM_COMMAND: u32 = 0x0111;
    const WM_TIMER: u32 = 0x0113;
    const WM_DEVICECHANGE: u32 = 0x0219;
    const WM_LBUTTONUP: u32 = 0x0202;
    const WM_RBUTTONUP: u32 = 0x0205;
    const WM_LBUTTONDOWN: u32 = 0x0201;
    const WM_MOUSEMOVE: u32 = 0x0200;

    const SW_HIDE: i32 = 0;
    const SW_SHOWNOACTIVATE: i32 = 4;
    const DBT_DEVTYP_DEVICEINTERFACE: u32 = 5;
    const DEVICE_NOTIFY_WINDOW_HANDLE: u32 = 0;
    const DIGCF_PRESENT: u32 = 0x2;
    const DIGCF_DEVICEINTERFACE: u32 = 0x10;
    const MF_STRING: u32 = 0x0000;
    const MF_SEPARATOR: u32 = 0x0800;
    const TPM_RIGHTBUTTON: u32 = 0x0002;
    const COLOR_KEY: u32 = 0x00FF00FF;
    const COLOR_FONDO: u32 = 0x003A1D1B;
    const COLOR_ACENTO: u32 = 0x00F6A66E;
    const COLOR_TEXTO: u32 = 0x00FFFFFF;
    const DT_CENTER: u32 = 0x1;
    const DT_VCENTER: u32 = 0x4;
    const DT_SINGLELINE: u32 = 0x20;
    const SPI_GETWORKAREA: u32 = 0x0030;
    const LWA_COLORKEY: u32 = 0x1;
    const KEY_SET_VALUE: u32 = 0x0002;
    const REG_SZ: u32 = 1;
    const HKEY_CURRENT_USER: isize = 0x8000_0001u32 as i32 as isize;

    static COUNT: AtomicUsize = AtomicUsize::new(0);
    static DIRTY: AtomicBool = AtomicBool::new(true);
    static TICKS: AtomicU32 = AtomicU32::new(0);
    static APP_PATH: OnceLock<PathBuf> = OnceLock::new();
    static ARRASTRANDO: AtomicBool = AtomicBool::new(false);
    static MOVIDA: AtomicBool = AtomicBool::new(false);
    static DRAG_X: AtomicI32 = AtomicI32::new(0);
    static DRAG_Y: AtomicI32 = AtomicI32::new(0);
    static INICIO_X: AtomicI32 = AtomicI32::new(0);
    static INICIO_Y: AtomicI32 = AtomicI32::new(0);

    #[link(name = "user32")]
    extern "system" {
        fn RegisterClassW(wc: *const WNDCLASSW) -> u16;
        fn CreateWindowExW(
            ex_style: u32,
            class_name: *const u16,
            window_name: *const u16,
            style: u32,
            x: i32,
            y: i32,
            width: i32,
            height: i32,
            parent: HWND,
            menu: HMENU,
            instance: HINSTANCE,
            param: *mut core::ffi::c_void,
        ) -> HWND;
        fn DefWindowProcW(hwnd: HWND, msg: u32, w_param: usize, l_param: isize) -> isize;
        fn GetMessageW(msg: *mut MSG, hwnd: HWND, min: u32, max: u32) -> i32;
        fn TranslateMessage(msg: *const MSG) -> i32;
        fn DispatchMessageW(msg: *const MSG) -> isize;
        fn PostQuitMessage(code: i32);
        fn ShowWindow(hwnd: HWND, cmd: i32) -> i32;
        fn SetTimer(hwnd: HWND, id: usize, ms: u32, proc: *const core::ffi::c_void) -> usize;
        fn FindWindowW(class_name: *const u16, title: *const u16) -> HWND;
        fn IsWindowVisible(hwnd: HWND) -> i32;
        fn IsIconic(hwnd: HWND) -> i32;
        fn GetSystemMetrics(index: i32) -> i32;
        fn SystemParametersInfoW(action: u32, param: u32, data: *mut RECT, update: u32) -> i32;
        fn InvalidateRect(hwnd: HWND, rect: *const RECT, erase: i32) -> i32;
        fn BeginPaint(hwnd: HWND, ps: *mut PAINTSTRUCT) -> HDC;
        fn EndPaint(hwnd: HWND, ps: *const PAINTSTRUCT) -> i32;
        fn GetClientRect(hwnd: HWND, rect: *mut RECT) -> i32;
        fn FillRect(hdc: HDC, rect: *const RECT, brush: HBRUSH) -> i32;
        fn DrawTextW(hdc: HDC, text: *const u16, len: i32, rect: *mut RECT, fmt: u32) -> i32;
        fn SetBkMode(hdc: HDC, mode: i32) -> i32;
        fn SetTextColor(hdc: HDC, color: u32) -> u32;
        fn CreatePopupMenu() -> HMENU;
        fn AppendMenuW(menu: HMENU, flags: u32, id: usize, text: *const u16) -> i32;
        fn TrackPopupMenu(
            menu: HMENU,
            flags: u32,
            x: i32,
            y: i32,
            reserved: i32,
            hwnd: HWND,
            rect: *const RECT,
        ) -> i32;
        fn DestroyMenu(menu: HMENU) -> i32;
        fn GetCursorPos(pt: *mut POINT) -> i32;
        fn GetWindowRect(hwnd: HWND, rect: *mut RECT) -> i32;
        fn SetWindowPos(
            hwnd: HWND,
            despues: HWND,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            flags: u32,
        ) -> i32;
        fn SetCapture(hwnd: HWND) -> HWND;
        fn ReleaseCapture() -> i32;
        fn SetForegroundWindow(hwnd: HWND) -> i32;
        fn PostMessageW(hwnd: HWND, msg: u32, w_param: usize, l_param: isize) -> i32;
        fn RegisterDeviceNotificationW(
            recipient: HANDLE,
            filter: *const core::ffi::c_void,
            flags: u32,
        ) -> isize;
        fn SetLayeredWindowAttributes(hwnd: HWND, key: u32, alpha: u8, flags: u32) -> i32;
        fn LoadCursorW(instance: HINSTANCE, name: *const u16) -> isize;
    }

    #[link(name = "gdi32")]
    extern "system" {
        fn CreateSolidBrush(color: u32) -> HBRUSH;
        fn CreatePen(style: i32, width: i32, color: u32) -> HPEN;
        fn SelectObject(hdc: HDC, obj: isize) -> isize;
        fn DeleteObject(obj: isize) -> i32;
        fn Ellipse(hdc: HDC, left: i32, top: i32, right: i32, bottom: i32) -> i32;
        fn CreateFontW(
            height: i32,
            width: i32,
            escapement: i32,
            orientation: i32,
            weight: i32,
            italic: u32,
            underline: u32,
            strikeout: u32,
            charset: u32,
            out_precision: u32,
            clip_precision: u32,
            quality: u32,
            pitch: u32,
            face: *const u16,
        ) -> HFONT;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleW(name: *const u16) -> HINSTANCE;
        fn GetLogicalDrives() -> u32;
        fn GetLastError() -> u32;
        fn CreateMutexW(attrs: *mut core::ffi::c_void, owner: i32, name: *const u16) -> HANDLE;
        fn CloseHandle(handle: HANDLE) -> i32;
        fn GetLocalTime(st: *mut SystemTime);
    }

    #[link(name = "advapi32")]
    extern "system" {
        fn RegOpenKeyExW(
            key: isize,
            subkey: *const u16,
            options: u32,
            sam: u32,
            result: *mut isize,
        ) -> i32;
        fn RegSetValueExW(
            key: isize,
            value: *const u16,
            reserved: u32,
            kind: u32,
            data: *const u8,
            len: u32,
        ) -> i32;
        fn RegCloseKey(key: isize) -> i32;
    }

    #[link(name = "setupapi")]
    extern "system" {
        fn SetupDiGetClassDevsW(
            class_guid: *const GUID,
            enumerator: *const u16,
            hwnd: HWND,
            flags: u32,
        ) -> isize;
        fn SetupDiEnumDeviceInfo(
            set: isize,
            index: u32,
            info: *mut SpDevinfoData,
        ) -> i32;
        fn SetupDiEnumDeviceInterfaces(
            set: isize,
            info: *mut SpDevinfoData,
            guid: *const GUID,
            index: u32,
            data: *mut SpDeviceInterfaceData,
        ) -> i32;
        fn SetupDiGetDeviceInterfaceDetailW(
            set: isize,
            data: *mut SpDeviceInterfaceData,
            detail: *mut core::ffi::c_void,
            detail_size: u32,
            required: *mut u32,
            info: *mut SpDevinfoData,
        ) -> i32;
        fn SetupDiDestroyDeviceInfoList(set: isize) -> i32;
    }

    #[repr(C)]
    struct SystemTime {
        year: u16,
        month: u16,
        day_of_week: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        milliseconds: u16,
    }

    fn wide(s: &str) -> Vec<u16> {
        OsStr::new(s)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    fn datos_locales() -> PathBuf {
        let base = std::env::var("LOCALAPPDATA")
            .or_else(|_| std::env::var("APPDATA"))
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("."));
        base.join("YoanPC").join("CatalogoRust")
    }

    fn app_hwnd() -> HWND {
        unsafe {
            let title = wide("Catálogo Premium");
            FindWindowW(std::ptr::null(), title.as_ptr())
        }
    }

    fn app_visible() -> bool {
        unsafe {
            let h = app_hwnd();
            h != 0 && IsWindowVisible(h) != 0 && IsIconic(h) == 0
        }
    }

    fn contar_wpd() -> usize {
        unsafe {
            let set = SetupDiGetClassDevsW(
                &GUID_WPD,
                std::ptr::null(),
                0,
                DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
            );
            if set == 0 || set == -1 {
                return 0;
            }
            let mut n = 0usize;
            for i in 0..64u32 {
                let mut data: SpDeviceInterfaceData = std::mem::zeroed();
                data.cb_size = std::mem::size_of::<SpDeviceInterfaceData>() as u32;
                if SetupDiEnumDeviceInterfaces(
                    set,
                    std::ptr::null_mut(),
                    &GUID_WPD,
                    i,
                    &mut data,
                ) == 0
                {
                    break;
                }
                let mut buf = vec![0u8; 2048];
                let cb: u32 = if cfg!(target_pointer_width = "64") { 8 } else { 6 };
                std::ptr::write_unaligned(buf.as_mut_ptr() as *mut u32, cb);
                let ok = SetupDiGetDeviceInterfaceDetailW(
                    set,
                    &mut data,
                    buf.as_mut_ptr() as *mut core::ffi::c_void,
                    buf.len() as u32,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                );
                if ok != 0 {
                    let ptr = buf.as_ptr().add(4) as *const u16;
                    let mut len = 0usize;
                    while len < 512 {
                        let c = *ptr.add(len);
                        if c == 0 {
                            break;
                        }
                        len += 1;
                    }
                    let path = String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len))
                        .to_lowercase();
                    if path.contains("usb#") {
                        n += 1;
                    }
                }
            }
            SetupDiDestroyDeviceInfoList(set);
            n
        }
    }

    fn contar_dispositivos(con_wifi: bool) -> usize {
        let mut n = 0usize;
        unsafe {
            let mask = GetLogicalDrives();
            for i in 0..26u32 {
                if mask & (1 << i) != 0 {
                    let mut root = ['A' as u16 + i as u16, ':' as u16, '\\' as u16, 0];
                    let tipo = GetDriveTypeW(root.as_mut_ptr());
                    if tipo == 2 {
                        n += 1;
                    }
                }
            }
        }
        n += contar_wpd();
        if con_wifi {
            if let Ok(t) = std::fs::read_to_string(datos_locales().join("burbuja_wifi.txt")) {
                if let Ok(v) = t.trim().parse::<usize>() {
                    n += v;
                }
            }
        }
        n
    }

    fn instalar_autostart() {
        let Ok(exe) = std::env::current_exe() else { return };
        let exe = exe.to_string_lossy().to_string();
        let valor = format!("\"{}\"", exe);
        let sub = wide("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
        let nombre = wide("CatalogoBurbuja");
        let datos = wide(&valor);
        unsafe {
            let mut key: isize = 0;
            if RegOpenKeyExW(HKEY_CURRENT_USER, sub.as_ptr(), 0, KEY_SET_VALUE, &mut key) == 0 {
                let _ = RegSetValueExW(
                    key,
                    nombre.as_ptr(),
                    0,
                    REG_SZ,
                    datos.as_ptr() as *const u8,
                    (datos.len() * 2) as u32,
                );
                let _ = RegCloseKey(key);
            }
        }
    }

    fn abrir_app() {
        // Si la app ya está abierta (aunque esté minimizada), solo se trae al
        // frente; nunca se lanza una ventana nueva.
        unsafe {
            let h = app_hwnd();
            if h != 0 {
                if IsIconic(h) != 0 {
                    ShowWindow(h, 9); // SW_RESTORE
                }
                ShowWindow(h, 5); // SW_SHOW
                SetForegroundWindow(h);
                return;
            }
        }
        if let Some(exe) = APP_PATH.get() {
            let _ = std::process::Command::new(exe).spawn();
            return;
        }
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                let app = dir.join("Catalogo.exe");
                let _ = std::process::Command::new(app).current_dir(dir).spawn();
            }
        }
    }

    fn pintar(hwnd: HWND) {
        unsafe {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut rc = RECT {
                left: 0,
                top: 0,
                right: 92,
                bottom: 92,
            };
            let _ = GetClientRect(hwnd, &mut rc);
            let bg = CreateSolidBrush(COLOR_KEY);
            FillRect(hdc, &rc, bg);
            let _ = DeleteObject(bg);
            let key_brush = CreateSolidBrush(COLOR_KEY);
            let old_brush = SelectObject(hdc, key_brush);
            let key_pen = CreatePen(5, 0, 0);
            let old_pen = SelectObject(hdc, key_pen);
            // Sombra exterior.
            let sombra = CreateSolidBrush(0x002A1610);
            SelectObject(hdc, sombra);
            let _ = Ellipse(hdc, 1, 2, rc.right - 1, rc.bottom);
            let _ = DeleteObject(sombra);
            // Aro de acento.
            let aro = CreateSolidBrush(COLOR_ACENTO);
            SelectObject(hdc, aro);
            let _ = Ellipse(hdc, 4, 4, rc.right - 4, rc.bottom - 4);
            let _ = DeleteObject(aro);
            // Cuerpo con degradado simulado en capas.
            let capas = [
                (8, 0x001E1152u32),
                (13, 0x00261A5E),
                (20, 0x0030226C),
                (30, 0x003B2B7A),
            ];
            for (margen, color) in capas {
                let b = CreateSolidBrush(color);
                SelectObject(hdc, b);
                let _ = Ellipse(
                    hdc,
                    margen,
                    margen,
                    rc.right - margen,
                    rc.bottom - margen,
                );
                let _ = DeleteObject(b);
            }
            // Brillo superior.
            let brillo = CreateSolidBrush(0x004B3676);
            SelectObject(hdc, brillo);
            let _ = Ellipse(hdc, 24, 12, rc.right - 24, 40);
            let _ = DeleteObject(brillo);
            SelectObject(hdc, old_pen);
            SelectObject(hdc, old_brush);
            let _ = DeleteObject(key_pen);
            let _ = DeleteObject(key_brush);
            let _ = SetBkMode(hdc, 1);
            let _ = SetTextColor(hdc, COLOR_TEXTO);
            let face = wide("Segoe UI");
            let n = COUNT.load(Ordering::Relaxed);
            let alto = if n >= 100 { -26 } else { -36 };
            let font = CreateFontW(alto, 0, 0, 0, 700, 0, 0, 0, 0, 0, 0, 0, 0, face.as_ptr());
            let old_font = SelectObject(hdc, font);
            let texto = wide(&n.to_string());
            let mut tr = RECT {
                left: 0,
                top: 8,
                right: rc.right,
                bottom: rc.bottom - 18,
            };
            DrawTextW(
                hdc,
                texto.as_ptr(),
                -1,
                &mut tr,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
            // Etiqueta inferior.
            let font2 = CreateFontW(-8, 0, 0, 0, 700, 0, 0, 0, 0, 0, 0, 0, 0, face.as_ptr());
            let old_font2 = SelectObject(hdc, font2);
            let etiqueta = wide("CATALOGO");
            let mut tr2 = RECT {
                left: 0,
                top: rc.bottom - 27,
                right: rc.right,
                bottom: rc.bottom - 11,
            };
            let _ = SetTextColor(hdc, 0x00D8C0A8);
            DrawTextW(
                hdc,
                etiqueta.as_ptr(),
                -1,
                &mut tr2,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
            SelectObject(hdc, old_font2);
            SelectObject(hdc, old_font);
            let _ = DeleteObject(font);
            let _ = DeleteObject(font2);
            let _ = EndPaint(hwnd, &ps);
        }
    }

    fn menu(hwnd: HWND) {
        unsafe {
            let m = CreatePopupMenu();
            let abrir = wide("Abrir Catálogo Premium");
            let salir = wide("Salir de la burbuja");
            AppendMenuW(m, MF_STRING, 1, abrir.as_ptr());
            AppendMenuW(m, MF_SEPARATOR, 0, std::ptr::null());
            AppendMenuW(m, MF_STRING, 2, salir.as_ptr());
            let mut pt = POINT { x: 0, y: 0 };
            let _ = GetCursorPos(&mut pt);
            let _ = TrackPopupMenu(
                m,
                TPM_RIGHTBUTTON,
                pt.x,
                pt.y,
                0,
                hwnd,
                std::ptr::null(),
            );
            let _ = DestroyMenu(m);
            let _ = PostMessageW(hwnd, 0, 0, 0);
        }
    }

    fn posicion_guardada() -> Option<(i32, i32)> {
        let texto = std::fs::read_to_string(datos_locales().join("burbuja_pos.txt")).ok()?;
        let mut partes = texto.trim().split(',');
        let x = partes.next()?.trim().parse().ok()?;
        let y = partes.next()?.trim().parse().ok()?;
        Some((x, y))
    }

    fn guardar_posicion(hwnd: HWND) {
        unsafe {
            let mut wr = RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            if GetWindowRect(hwnd, &mut wr) != 0 {
                let dir = datos_locales();
                let _ = std::fs::create_dir_all(&dir);
                let _ = std::fs::write(
                    dir.join("burbuja_pos.txt"),
                    format!("{},{}", wr.left, wr.top),
                );
            }
        }
    }

    unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: usize, lp: isize) -> isize {
        match msg {
            WM_CREATE => {
                SetTimer(hwnd, 1, 1000, std::ptr::null());
                0
            }
            WM_TIMER => {
                let visible = app_visible();
                let app_running = app_hwnd() != 0;
                ShowWindow(
                    hwnd,
                    if visible { SW_HIDE } else { SW_SHOWNOACTIVATE },
                );
                let t = TICKS.fetch_add(1, Ordering::Relaxed);
                if DIRTY.swap(false, Ordering::Relaxed) || t % 5 == 0 {
                    let n = contar_dispositivos(app_running);
                    if n != COUNT.load(Ordering::Relaxed) || t % 5 == 0 {
                        COUNT.store(n, Ordering::Relaxed);
                        InvalidateRect(hwnd, std::ptr::null(), 1);
                    }
                }
                0
            }
            WM_DEVICECHANGE => {
                DIRTY.store(true, Ordering::Relaxed);
                let _ = lp;
                1
            }
            WM_PAINT => {
                pintar(hwnd);
                0
            }
            WM_LBUTTONDOWN => {
                let mut pt = POINT { x: 0, y: 0 };
                let mut wr = RECT {
                    left: 0,
                    top: 0,
                    right: 0,
                    bottom: 0,
                };
                let _ = GetCursorPos(&mut pt);
                let _ = GetWindowRect(hwnd, &mut wr);
                DRAG_X.store(pt.x - wr.left, Ordering::Relaxed);
                DRAG_Y.store(pt.y - wr.top, Ordering::Relaxed);
                INICIO_X.store(pt.x, Ordering::Relaxed);
                INICIO_Y.store(pt.y, Ordering::Relaxed);
                MOVIDA.store(false, Ordering::Relaxed);
                ARRASTRANDO.store(true, Ordering::Relaxed);
                SetCapture(hwnd);
                0
            }
            WM_MOUSEMOVE => {
                if ARRASTRANDO.load(Ordering::Relaxed) {
                    let mut pt = POINT { x: 0, y: 0 };
                    let _ = GetCursorPos(&mut pt);
                    let dx = (pt.x - INICIO_X.load(Ordering::Relaxed)).abs();
                    let dy = (pt.y - INICIO_Y.load(Ordering::Relaxed)).abs();
                    if dx > 3 || dy > 3 {
                        MOVIDA.store(true, Ordering::Relaxed);
                    }
                    let x = pt.x - DRAG_X.load(Ordering::Relaxed);
                    let y = pt.y - DRAG_Y.load(Ordering::Relaxed);
                    // SWP_NOSIZE | SWP_NOACTIVATE
                    let _ = SetWindowPos(hwnd, -1isize, x, y, 0, 0, 0x0001 | 0x0010);
                }
                0
            }
            WM_LBUTTONUP => {
                let movida = MOVIDA.load(Ordering::Relaxed);
                if ARRASTRANDO.swap(false, Ordering::Relaxed) {
                    let _ = ReleaseCapture();
                    if movida {
                        guardar_posicion(hwnd);
                    } else {
                        abrir_app();
                    }
                } else {
                    abrir_app();
                }
                0
            }
            WM_RBUTTONUP => {
                menu(hwnd);
                0
            }
            WM_COMMAND => {
                match wp & 0xFFFF {
                    1 => abrir_app(),
                    2 => PostQuitMessage(0),
                    _ => {}
                }
                0
            }
            WM_CLOSE => {
                let _ = hwnd;
                PostQuitMessage(0);
                0
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }

    pub fn ejecutar() {
        unsafe {
            let mutex = CreateMutexW(
                std::ptr::null_mut(),
                1,
                wide("Local\\CatalogoBurbujaMutex").as_ptr(),
            );
            if GetLastError() == 183 {
                let _ = CloseHandle(mutex);
                return;
            }
            let exe = std::env::current_exe().ok();
            if let Some(dir) = exe.as_ref().and_then(|e| e.parent()) {
                let _ = APP_PATH.set(dir.join("Catalogo.exe"));
            }
            instalar_autostart();

            let class_name = wide("CatalogoBurbuja");
            let hinst = GetModuleHandleW(std::ptr::null());
            let wc = WNDCLASSW {
                style: 0,
                lpfn_wnd_proc: Some(wndproc),
                cb_cls_extra: 0,
                cb_wnd_extra: 0,
                h_instance: hinst,
                h_icon: 0,
                h_cursor: LoadCursorW(0, 32649 as *const u16),
                h_br_background: CreateSolidBrush(COLOR_KEY),
                lpsz_menu_name: std::ptr::null(),
                lpsz_class_name: class_name.as_ptr(),
            };
            let _ = RegisterClassW(&wc);
            let mut work = RECT {
                left: 0,
                top: 0,
                right: GetSystemMetrics(0),
                bottom: GetSystemMetrics(1),
            };
            let _ = SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut work, 0);
            let tam = 92;
            let mut x = work.right - tam - 16;
            let mut y = work.bottom - tam - 16;
            if let Some((gx, gy)) = posicion_guardada() {
                let max_x = (work.right - tam).max(work.left);
                let max_y = (work.bottom - tam).max(work.top);
                x = gx.clamp(work.left, max_x);
                y = gy.clamp(work.top, max_y);
            }
            let hwnd = CreateWindowExW(
                0x0008_0008 | 0x0000_0080 | 0x0008_0000,
                class_name.as_ptr(),
                class_name.as_ptr(),
                0x8000_0000 | 0x1000_0000,
                x,
                y,
                tam,
                tam,
                0,
                0,
                hinst,
                std::ptr::null_mut(),
            );
            if hwnd == 0 {
                return;
            }
            let _ = SetLayeredWindowAttributes(hwnd, COLOR_KEY, 255, LWA_COLORKEY);
            let mut filtro = DevBroadcastDeviceinterface {
                dbcc_size: std::mem::size_of::<DevBroadcastDeviceinterface>() as u32,
                dbcc_devicetype: DBT_DEVTYP_DEVICEINTERFACE,
                dbcc_reserved: 0,
                dbcc_classguid: GUID_USB_DEVICE,
                dbcc_name: [0],
            };
            let _ = RegisterDeviceNotificationW(
                hwnd,
                &filtro as *const _ as *const core::ffi::c_void,
                DEVICE_NOTIFY_WINDOW_HANDLE,
            );
            filtro.dbcc_classguid = GUID_WPD;
            let _ = RegisterDeviceNotificationW(
                hwnd,
                &filtro as *const _ as *const core::ffi::c_void,
                DEVICE_NOTIFY_WINDOW_HANDLE,
            );
            COUNT.store(contar_dispositivos(false), Ordering::Relaxed);
            ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, 0, 0, 0) > 0 {
                let _ = TranslateMessage(&msg);
                let _ = DispatchMessageW(&msg);
            }
        }
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetDriveTypeW(root: *const u16) -> u32;
    }
}
