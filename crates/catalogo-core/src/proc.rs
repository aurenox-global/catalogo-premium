//! Procesos auxiliares sin ventana de consola.
//!
//! La app es de subsistema GUI: cada vez que lanza un programa de consola
//! (reg, powershell, cmd) Windows crea una consola nueva y el usuario ve
//! parpadear ventanas negras. Con CREATE_NO_WINDOW no se crea ninguna.

use std::process::Command;

/// Flag de CreateProcess que impide crear la ventana de consola.
#[cfg(windows)]
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Igual que `Command::new`, pero sin ventana en Windows.
pub fn comando(programa: &str) -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new(programa);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}
