// The one door to the engine. In the window it is a Tauri command. In a plain browser (`npm run dev` beside the
// development bridge) it is HTTP on this computer, and the file pickers become typed paths.

import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { getCurrentWebview } from '@tauri-apps/api/webview';
import { open, save } from '@tauri-apps/plugin-dialog';
import type { Problem } from './types';

const inTauri = '__TAURI_INTERNALS__' in window;

export async function call<T>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  if (inTauri) return invoke<T>('call', { cmd, args });
  const r = await fetch('/rpc', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ cmd, args }) });
  const body = (await r.json()) as { ok: boolean; result: T; error: Problem };
  if (!body.ok) throw body.error;
  return body.result;
}

export function problem(e: unknown): Problem {
  if (e && typeof e === 'object' && 'message' in e) {
    const p = e as Partial<Problem>;
    return { kind: p.kind ?? 'failed', choice: p.choice ?? null, message: String(p.message) };
  }
  return { kind: 'failed', choice: null, message: String(e) };
}

/** Opens the folder that holds the new file. The engine knows which file it made; the window cannot name another. */
export const reveal = () => (inTauri ? invoke('reveal') : Promise.resolve());
/** Opens the download page in the browser. */
export const releases = () => (inTauri ? invoke('releases') : Promise.resolve());
/** The files the computer asked the program to open, by a double click for example. Each is given once. */
export const startup = () => (inTauri ? invoke<string[]>('startup') : Promise.resolve([] as string[]));
/** A Mac can ask for another file while the program is open. */
export const onOpened = async (f: () => void): Promise<() => void> => (inTauri ? listen('opened', f) : () => {});

export async function onDrop(drop: (paths: string[]) => void, over: (on: boolean) => void): Promise<() => void> {
  if (!inTauri) return () => {};
  return getCurrentWebview().onDragDropEvent((e) => {
    over(e.payload.type === 'enter' || e.payload.type === 'over');
    if (e.payload.type === 'drop' && e.payload.paths.length) drop(e.payload.paths);
  });
}

const typed = (title: string, start = '') => window.prompt(`${title}: type the full path`, start);

export async function pickFiles(extensions: string[]): Promise<string[]> {
  if (!inTauri) return (typed('Choose a file') ?? '').split('|').filter(Boolean);
  const r = await open({ title: 'Choose a file', multiple: true, filters: [{ name: 'Research files', extensions }, { name: 'All files', extensions: ['*'] }] });
  return r ?? [];
}
export async function pickFolder(title: string, startAt?: string): Promise<string | null> {
  return inTauri ? open({ title, directory: true, defaultPath: startAt || undefined }) : typed(title, startAt);
}
export async function pickSave(title: string, startAt: string, extension: string, name: string): Promise<string | null> {
  return inTauri ? save({ title, defaultPath: startAt || undefined, filters: [{ name, extensions: [extension] }] }) : typed(title, startAt);
}
