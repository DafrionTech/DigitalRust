"""Walk the AT-SPI tree (what Orca reads) and print every accessible of the gallery app."""
import sys
import time

import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi  # noqa: E402


def walk(node, depth=0):
    try:
        name, role = node.get_name(), node.get_role_name()
        states = node.get_state_set()
        flags = [s for s, st in (("focusable", Atspi.StateType.FOCUSABLE), ("focused", Atspi.StateType.FOCUSED)) if states.contains(st)]
    except Exception as e:  # a node can vanish mid-walk
        print("  " * depth + f"<error {e}>")
        return 0
    print("  " * depth + f"{role} {name!r} {' '.join(flags)}".rstrip())
    n = 1
    for i in range(node.get_child_count()):
        n += walk(node.get_child_at_index(i), depth + 1)
    return n


desktop = Atspi.get_desktop(0)
for _ in range(20):
    apps = [desktop.get_child_at_index(i) for i in range(desktop.get_child_count())]
    if apps:
        break
    time.sleep(0.5)
print(f"AT-SPI applications on the bus: {len(apps)}")
total = sum(walk(a) for a in apps)
print(f"accessible objects: {total}")
sys.exit(0 if total > 5 else 1)
