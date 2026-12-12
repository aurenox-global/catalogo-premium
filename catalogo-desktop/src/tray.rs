//! Icono en la bandeja del sistema (Windows).

#[cfg(target_os = "windows")]
mod win {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;

    type Hwnd = isize;
    type Hinstance = isize;

    #[repr(C)]
    struct WndClassW {
        style: u32,
        lpfn_wnd_proc: Option<unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize>,
        cb_cls_extra: i32,
        cb_wnd_extra: i32,
        h_instance: Hinstance,
        h_icon: isize,
        h_cursor: isize,
        hbr_background: isize,
        lpsz_menu_name: *const u16,
        lpsz_class_name: *const u16,
    }

    #[repr(C)]
    struct NotifyIconDataW {
        cb_size: u32,
        h_wnd: Hwnd,
        u_id: u32,
        u_flags: u32,
        u_callback_message: u32,
        h_icon: isize,
        sz_tip: [u16; 128],
        dw_state: u32,
        dw_state_mask: u32,
        sz_info: [u16; 256],
        u_timeout_or_version: u32,
        sz_info_title: [u16; 64],
        dw_info_flags: u32,
        guid_item: [u8; 16],
        h_balloon_icon: isize,
    }

    #[repr(C)]
    struct Msg {
        hwnd: Hwnd,
        message: u32,
        w_param: usize,
        l_param: isize,
        time: u32,
        pt_x: i32,
        pt_y: i32,
    }

    #[repr(C)]
    struct Point {
        x: i32,
        y: i32,
    }

    const WM_APP: u32 = 0x8000;
    const WM_TRAY: u32 = WM_APP + 1;
    const WM_LBUTTONDBLCLK: u32 = 0x0203;
    const WM_RBUTTONUP: u32 = 0x0205;
    const WM_COMMAND: u32 = 0x0111;
    const NIM_ADD: u32 = 0;
    const NIM_DELETE: u32 = 2;
    const NIF_MESSAGE: u32 = 1;
    const NIF_ICON: u32 = 2;
    const NIF_TIP: u32 = 4;
    const MF_STRING: u32 = 0;
    const TPM_RETURNCMD: u32 = 0x0100;
    const TPM_NONOTIFY: u32 = 0x0080;
    const SW_RESTORE: i32 = 9;
    const SW_SHOW: i32 = 5;

    #[link(name = "shell32")]
    extern "system" {
        fn Shell_NotifyIconW(mensaje: u32, datos: *const NotifyIconDataW) -> i32;
    }

    #[link(name = "user32")]
    extern "system" {
        fn RegisterClassW(clase: *const WndClassW) -> u16;
        fn CreateWindowExW(
            ex: u32,
            clase: *const u16,
            titulo: *const u16,
            estilo: u32,
            x: i32,
            y: i32,
            w: i32,
            h: i32,
            padre: Hwnd,
            menu: isize,
            inst: Hinstance,
            param: isize,
        ) -> Hwnd;
        fn DefWindowProcW(h: Hwnd, m: u32, w: usize, l: isize) -> isize;
        fn GetMessageW(msg: *mut Msg, h: Hwnd, min: u32, max: u32) -> i32;
        fn TranslateMessage(msg: *const Msg) -> i32;
        fn DispatchMessageW(msg: *const Msg) -> isize;
        fn FindWindowW(clase: *const u16, titulo: *const u16) -> Hwnd;
        fn ShowWindow(h: Hwnd, cmd: i32) -> i32;
        fn SetForegroundWindow(h: Hwnd) -> i32;
        fn IsWindowVisible(h: Hwnd) -> i32;
        fn LoadIconW(inst: Hinstance, nombre: *const u16) -> isize;
        fn CreatePopupMenu() -> isize;
        fn AppendMenuW(menu: isize, flags: u32, id: usize, texto: *const u16) -> i32;
        fn TrackPopupMenu(
            menu: isize,
            flags: u32,
            x: i32,
            y: i32,
            reservado: i32,
            h: Hwnd,
            rect: *const u8,
        ) -> usize;
        fn DestroyMenu(menu: isize) -> i32;
        fn PostMessageW(h: Hwnd, m: u32, w: usize, l: isize) -> i32;
        fn GetCursorPos(p: *mut Point) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleW(nombre: *const u16) -> Hinstance;
    }

    const ID_MOSTRAR: usize = 1;
    const ID_SALIR: usize = 2;

    fn wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
    }

    unsafe fn ventana_principal() -> Hwnd {
        let por_titulo = FindWindowW(std::ptr::null(), wide("Catálogo Premium").as_ptr());
        if por_titulo != 0 {
            return por_titulo;
        }
        FindWindowW(wide("CatalogoPremium").as_ptr(), std::ptr::null())
    }

    unsafe extern "system" fn wnd_proc(h: Hwnd, msg: u32, w: usize, l: isize) -> isize {
        if msg == WM_TRAY {
            let evento = (l as u32) & 0xFFFF;
            if evento == WM_LBUTTONDBLCLK {
                let v = ventana_principal();
                if v != 0 {
                    ShowWindow(v, SW_RESTORE);
                    SetForegroundWindow(v);
                }
            } else if evento == WM_RBUTTONUP || evento == 0x0204 {
                let menu = CreatePopupMenu();
                AppendMenuW(menu, MF_STRING, ID_MOSTRAR, wide("Mostrar Catálogo").as_ptr());
                AppendMenuW(menu, MF_STRING, ID_SALIR, wide("Salir").as_ptr());
                let mut pt = Point { x: 0, y: 0 };
                GetCursorPos(&mut pt);
                SetForegroundWindow(h);
                let elegido = TrackPopupMenu(
                    menu,
                    TPM_RETURNCMD | TPM_NONOTIFY,
                    pt.x,
                    pt.y,
                    0,
                    h,
                    std::ptr::null(),
                );
                DestroyMenu(menu);
                if elegido == ID_MOSTRAR {
                    let v = ventana_principal();
                    if v != 0 {
                        ShowWindow(v, SW_RESTORE);
                        SetForegroundWindow(v);
                    }
                } else if elegido == ID_SALIR {
                    let v = ventana_principal();
                    if v != 0 {
                        let _ = IsWindowVisible(v);
                        PostMessageW(v, 0x0010, 0, 0); // WM_CLOSE
                    }
                }
            }
            return 0;
        }
        if msg == WM_COMMAND {
            let id = w & 0xFFFF;
            if id == ID_MOSTRAR {
                let v = ventana_principal();
                if v != 0 {
                    ShowWindow(v, SW_RESTORE);
                    SetForegroundWindow(v);
                }
            }
            return 0;
        }
        DefWindowProcW(h, msg, w, l)
    }

    pub fn iniciar() {
        std::thread::spawn(|| unsafe {
            let inst = GetModuleHandleW(std::ptr::null());
            let clase = wide("CatalogoTrayIcon");
            let wc = WndClassW {
                style: 0,
                lpfn_wnd_proc: Some(wnd_proc),
                cb_cls_extra: 0,
                cb_wnd_extra: 0,
                h_instance: inst,
                h_icon: 0,
                h_cursor: 0,
                hbr_background: 0,
                lpsz_menu_name: std::ptr::null(),
                lpsz_class_name: clase.as_ptr(),
            };
            RegisterClassW(&wc);
            let h = CreateWindowExW(
                0,
                clase.as_ptr(),
                wide("CatalogoTray").as_ptr(),
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                inst,
                0,
            );
            if h == 0 {
                return;
            }
            // Icono de la propia app (recurso 1 del exe); si no existe, el genérico.
            let mut icono = LoadIconW(inst, 1 as *const u16);
            if icono == 0 {
                icono = LoadIconW(inst, 32512 as *const u16);
            }
            let mut datos = NotifyIconDataW {
                cb_size: std::mem::size_of::<NotifyIconDataW>() as u32,
                h_wnd: h,
                u_id: 1,
                u_flags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
                u_callback_message: WM_TRAY,
                h_icon: icono,
                sz_tip: [0; 128],
                dw_state: 0,
                dw_state_mask: 0,
                sz_info: [0; 256],
                u_timeout_or_version: 0,
                sz_info_title: [0; 64],
                dw_info_flags: 0,
                guid_item: [0; 16],
                h_balloon_icon: 0,
            };
            let tip = wide("Catálogo Premium");
            for (i, c) in tip.iter().take(127).enumerate() {
                datos.sz_tip[i] = *c;
            }
            Shell_NotifyIconW(NIM_ADD, &datos);
            let mut msg = Msg {
                hwnd: 0,
                message: 0,
                w_param: 0,
                l_param: 0,
                time: 0,
                pt_x: 0,
                pt_y: 0,
            };
            while GetMessageW(&mut msg, 0, 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            Shell_NotifyIconW(NIM_DELETE, &datos);
        });
    }
}

#[cfg(target_os = "windows")]
pub fn iniciar() {
    win::iniciar();
}

#[cfg(not(target_os = "windows"))]
pub fn iniciar() {}
