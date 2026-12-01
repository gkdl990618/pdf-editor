import React, { useEffect } from "react";
import { create } from "zustand";

export interface MenuItem { label?: string; icon?: React.ReactNode; onClick?: () => void; divider?: boolean; disabled?: boolean }

const useMenu = create<{ menu: { x: number; y: number; items: MenuItem[] } | null }>(() => ({ menu: null }));

export function showMenu(x: number, y: number, items: MenuItem[]) {
  useMenu.setState({ menu: { x, y, items } });
}

export default function ContextMenu() {
  const menu = useMenu((s) => s.menu);
  useEffect(() => {
    if (!menu) return;
    const close = () => useMenu.setState({ menu: null });
    const t = setTimeout(() => {
      window.addEventListener("pointerdown", close, { once: true });
      window.addEventListener("blur", close, { once: true });
    }, 0);
    return () => {
      clearTimeout(t);
      window.removeEventListener("pointerdown", close);
      window.removeEventListener("blur", close);
    };
  }, [menu]);
  if (!menu) return null;
  const x = Math.min(menu.x, window.innerWidth - 200);
  const y = Math.min(menu.y, window.innerHeight - menu.items.length * 31 - 10);
  return (
    <div className="ctxmenu" style={{ left: x, top: y }} onPointerDown={(e) => e.stopPropagation()}>
      {menu.items.map((it, i) =>
        it.divider ? (
          <hr key={i} />
        ) : (
          <button
            key={i}
            disabled={it.disabled}
            onClick={() => {
              useMenu.setState({ menu: null });
              it.onClick?.();
            }}
          >
            {it.icon}
            {it.label}
          </button>
        ),
      )}
    </div>
  );
}
