#!/bin/bash
# Verifica la accesibilidad de un ejemplo contra AT-SPI (el bus que usa Orca en Linux)
# sin tocar la configuración de la sesión: crea un bus D-Bus privado, activa la
# accesibilidad solo ahí, lanza la app y vuelca su árbol.
#
# Uso:  tools/a11y-check.sh <binario> <nombre-app> [nombre-de-nodo-a-pulsar]
# Ej.:  cargo build -p contador && tools/a11y-check.sh target/debug/contador contador "+"
#
# Ojo: la app corre con tu HOME. `tareas` guarda en ~/.local/share/rustui-tareas.txt;
# para no tocarlo, ejecuta con otro HOME: HOME=/tmp/prueba tools/a11y-check.sh ...
set -euo pipefail
if [[ -z "${RUSTUI_A11Y_INNER:-}" ]]; then
    exec env RUSTUI_A11Y_INNER=1 dbus-run-session -- "$0" "$@" 2> >(grep -v 'dbus-daemon\|fusermount' >&2)
fi
BIN="$1"; shift
HERE="$(cd "$(dirname "$0")" && pwd)"
/usr/lib/at-spi-bus-launcher --launch-immediately >/dev/null 2>&1 &
sleep 1.5
/usr/lib/at-spi2-registryd --use-gnome-session=false >/dev/null 2>&1 &
sleep 1
dbus-send --session --print-reply --dest=org.a11y.Bus /org/a11y/bus \
    org.freedesktop.DBus.Properties.Set string:org.a11y.Status string:IsEnabled variant:boolean:true >/dev/null
# X11 (XWayland) para no depender del compositor.
env -u WAYLAND_DISPLAY timeout 20 "$BIN" >/dev/null 2>&1 &
sleep 4
python3 -I "$HERE/atspi_dump.py" "$@"
