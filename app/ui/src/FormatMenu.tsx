// The format list: type to search it, arrow keys to move. The formats used last come first.

import { useId, useRef, useState } from 'react';
import type { Format } from './types';

export function FormatMenu(props: { label: string; formats: Format[]; recent: string[]; value: string; set: (id: string) => void }) {
  const id = useId();
  const box = useRef<HTMLInputElement>(null);
  const [open, setOpen] = useState(false);
  const [text, setText] = useState('');
  const [at, setAt] = useState(0);
  const now = props.formats.find((f) => f.id === props.value);

  const q = text.trim().toLowerCase();
  const fits = props.formats.filter((f) => !q || f.name.toLowerCase().includes(q) || f.exts.some((e) => `.${e}`.includes(q)));
  const used = q ? [] : props.recent.flatMap((r) => fits.filter((f) => f.id === r)).slice(0, 3);
  const groups: [string, Format[]][] = [['Used last', used]];
  for (const f of fits.filter((f) => !used.includes(f))) {
    const g = groups.find((x) => x[0] === f.group);
    if (g) g[1].push(f);
    else groups.push([f.group, [f]]);
  }
  const flat = groups.flatMap((g) => g[1]);

  const show = () => {
    setText('');
    setAt(Math.max(0, props.recent.length && !now ? 0 : flat.findIndex((f) => f.id === props.value)));
    setOpen(true);
  };
  const take = (f?: Format) => {
    if (!f) return;
    setOpen(false);
    props.set(f.id);
  };
  const move = (to: number) => {
    const k = (to + flat.length) % Math.max(1, flat.length);
    setAt(k);
    document.getElementById(`${id}-${flat[k]?.id}`)?.scrollIntoView({ block: 'nearest' });
  };

  return (
    <div className="menu">
      <input
        ref={box}
        id={`${id}-box`}
        role="combobox"
        aria-label={props.label}
        aria-expanded={open}
        aria-controls={`${id}-list`}
        aria-autocomplete="list"
        aria-activedescendant={open && flat[at] ? `${id}-${flat[at].id}` : undefined}
        autoComplete="off"
        spellCheck={false}
        placeholder={open ? (now?.name ?? 'Type to search') : 'Choose the new format'}
        value={open ? text : (now?.name ?? '')}
        onClick={() => (open ? undefined : show())}
        onBlur={() => setOpen(false)}
        onChange={(e) => {
          setText(open ? e.target.value : e.target.value.slice((now?.name ?? '').length));
          setAt(0);
          setOpen(true);
        }}
        onKeyDown={(e) => {
          if (e.ctrlKey || e.metaKey) return;
          if (!open && ['ArrowDown', 'ArrowUp', 'Enter', ' '].includes(e.key)) {
            e.preventDefault();
            show();
          } else if (open && e.key === 'ArrowDown') {
            e.preventDefault();
            move(at + 1);
          } else if (open && e.key === 'ArrowUp') {
            e.preventDefault();
            move(at - 1);
          } else if (open && e.key === 'Enter') {
            e.preventDefault();
            take(flat[at]);
          } else if (open && e.key === 'Escape') {
            e.preventDefault();
            setOpen(false);
          }
        }}
      />
      <svg className="arrow" width="12" height="12" viewBox="0 0 12 12" aria-hidden="true">
        <path d="M2 4l4 4 4-4" fill="none" stroke="currentColor" strokeWidth="1.8" />
      </svg>
      {open && (
        <div className="list" role="listbox" id={`${id}-list`} aria-label={props.label}>
          {groups
            .filter((g) => g[1].length)
            .map(([name, list]) => (
              <div key={name} role="group" aria-labelledby={`${id}-${name}`}>
                <div className="grouphead" id={`${id}-${name}`}>
                  {name}
                </div>
                {list.map((f) => (
                  <div
                    key={f.id}
                    id={`${id}-${f.id}`}
                    role="option"
                    aria-selected={f.id === props.value}
                    className={flat[at] === f ? 'at' : ''}
                    onMouseDown={(e) => {
                      e.preventDefault();
                      take(f);
                    }}
                    onMouseMove={() => setAt(flat.indexOf(f))}
                  >
                    {f.name}
                    {f.id === props.value && <span aria-hidden="true"> ✓</span>}
                  </div>
                ))}
              </div>
            ))}
          {!flat.length && <div className="grouphead">No format has “{text}” in its name</div>}
        </div>
      )}
    </div>
  );
}
