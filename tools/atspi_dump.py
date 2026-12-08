#!/usr/bin/env python3
"""Imprime el árbol AT-SPI de una app (y opcionalmente ejecuta la acción por defecto
de un nodo, como haría Orca). Uso: atspi_dump.py <nombre-app> [nombre-de-nodo]"""
import sys, time
import gi
gi.require_version('Atspi', '2.0')
from gi.repository import Atspi

def dump(acc, depth=0, out=None):
    role = acc.get_role_name()
    name = acc.get_name() or ''
    extra = ''
    try:
        st = acc.get_state_set()
        if st.contains(Atspi.StateType.CHECKED): extra += ' [checked]'
        if st.contains(Atspi.StateType.FOCUSED): extra += ' [focused]'
    except Exception: pass
    try:
        t = acc.get_text_iface() if hasattr(acc, 'get_text_iface') else None
        if t is not None:
            txt = Atspi.Text.get_text(t, 0, Atspi.Text.get_character_count(t))
            if txt and txt != name: extra += f' text={txt!r}'
    except Exception: pass
    print('  ' * depth + f'{role}: {name!r}{extra}')
    for i in range(acc.get_child_count()):
        dump(acc.get_child_at_index(i), depth + 1)

target = sys.argv[1]
for _ in range(40):
    desktop = Atspi.get_desktop(0)
    for i in range(desktop.get_child_count()):
        app = desktop.get_child_at_index(i)
        if app and target in (app.get_name() or ''):
            dump(app)
            if len(sys.argv) > 2:
                # Ejecuta la acción por defecto del primer nodo con ese nombre, como haría Orca.
                def find(acc):
                    if (acc.get_name() or '') == sys.argv[2]:
                        return acc
                    for j in range(acc.get_child_count()):
                        r = find(acc.get_child_at_index(j))
                        if r: return r
                node = find(app)
                act = node.get_action_iface()
                print(f'\n>>> acción {act.get_action_description(0) or "acción 0"!r} sobre {sys.argv[2]!r}')
                act.do_action(0)
                time.sleep(1.0)
                dump(app)
            sys.exit(0)
    time.sleep(0.25)
print('app no encontrada; apps:', [desktop.get_child_at_index(i).get_name() for i in range(desktop.get_child_count())])
sys.exit(1)
