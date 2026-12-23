import { useCallback, useEffect, useRef, useState } from 'react';
import icon from './icon.svg';
import { call, onDrop, onOpened, pickFiles, pickSave, problem, reveal, startup } from './bridge';
import { FormatMenu } from './FormatMenu';
import { Help } from './Help';
import { Cases, Folder, Preview, Settings, tidy, Variables, type Edit } from './Options';
import { Findings, Fold, Modal, Sign, Working } from './parts';
import type { Checked, Done, Exists, Format, Input, Loaded, Opened, Problem, Saved } from './types';
import { version } from '../package.json';

const kept = (key: string, or: string) => {
  try {
    return localStorage.getItem(key) ?? or;
  } catch {
    return or;
  }
};
const keep = (key: string, v: string) => {
  try {
    localStorage.setItem(key, v);
  } catch {
    // A window that cannot keep settings works without them.
  }
};
const blank = (input: Input): Saved => ({ version: 1, input, output: { file: '' } });
/** Something a saved transfer would do that needs a yes. */
interface Question {
  title: string;
  text: string;
  list: string[];
  yes: string;
  no: string;
  answer: (yes: boolean) => void;
}
const base = (p: string) => p.replace(/^.*[\\/]/, '');
const folderOf = (p: string) => p.slice(0, p.length - base(p).length).replace(/[\\/]$/, '');

export function App() {
  const [formats, setFormats] = useState<Format[]>([]);
  const [recent, setRecent] = useState<string[]>(() => kept('recent', '').split(',').filter(Boolean));
  const [theme, setTheme] = useState(() => kept('theme', 'auto'));
  const [saved, setSaved] = useState<Saved | null>(null);
  const [info, setInfo] = useState<Opened | null>(null);
  const [own, setOwn] = useState(false); // the person chose the new file's name
  const [checked, setChecked] = useState<Checked | null>(null);
  /** What went wrong with something the person did. It stays until they do something else. */
  const [wrong, setWrong] = useState<Problem | null>(null);
  /** What is wrong with the settings as they are. The next check takes its place. */
  const [unfit, setUnfit] = useState<Problem | null>(null);
  const [work, setWork] = useState<'' | 'Opening' | 'Transferring'>('');
  const [away, setAway] = useState(false); // a folder is being converted
  const [exists, setExists] = useState<Exists | null>(null);
  const [done, setDone] = useState<Done | null>(null);
  const [question, setQuestion] = useState<Question | null>(null);
  const [help, setHelp] = useState<string | null>(null);
  const [over, setOver] = useState(false);
  const [said, setSaid] = useState('');
  const result = useRef<HTMLHeadingElement>(null);
  const turn = useRef(0);
  const busy = work !== '' || away;

  useEffect(() => {
    const dark = window.matchMedia('(prefers-color-scheme: dark)');
    const more = window.matchMedia('(prefers-contrast: more)');
    const put = () => (document.documentElement.dataset.theme = theme !== 'auto' ? theme : more.matches ? 'contrast' : dark.matches ? 'dark' : 'light');
    put();
    keep('theme', theme);
    dark.addEventListener('change', put);
    more.addEventListener('change', put);
    return () => {
      dark.removeEventListener('change', put);
      more.removeEventListener('change', put);
    };
  }, [theme]);

  const used = useCallback((id: string) => {
    setRecent((r) => {
      const next = [id, ...r.filter((x) => x !== id)].slice(0, 5);
      keep('recent', next.join(','));
      return next;
    });
  }, []);

  const ask = useCallback(
    (q: Omit<Question, 'answer'>) =>
      new Promise<boolean>((answer) =>
        setQuestion({
          ...q,
          answer: (yes) => {
            setQuestion(null);
            answer(yes);
          },
        }),
      ),
    [],
  );

  /** Opens a file with the settings a saved transfer holds, or as it comes. True when it opened. */
  const openAs = useCallback(async (s: Saved, mine: boolean) => {
    const me = ++turn.current;
    setWork('Opening');
    setWrong(null);
    setUnfit(null);
    setChecked(null);
    setDone(null);
    setSaid('');
    try {
      const o = await call<Opened>('open', { input: s.input });
      if (me !== turn.current) return false;
      let to = s.output.format;
      if (!to) {
        const last = kept('recent', '').split(',').find((r) => o.targets.includes(r) && r !== o.format);
        to = last ?? (o.targets.length === 1 ? o.targets[0] : undefined);
      } else if (!o.targets.includes(to) && !(to === 'qdc' && s.codebook?.code)) {
        to = undefined;
      }
      const file = mine && s.output.file ? s.output.file : to ? await call<string>('place', { path: s.input.file, to }) : '';
      if (me !== turn.current) return false;
      setInfo(o);
      setOwn(mine);
      setSaved({ ...s, output: { ...s.output, format: to, file } });
      return true;
    } catch (e) {
      if (me === turn.current && problem(e).kind !== 'cancelled') setWrong({ ...problem(e), unopened: base(s.input.file) });
      return false;
    } finally {
      if (me === turn.current) setWork('');
    }
  }, []);

  const openPaths = useCallback(
    async (paths: string[]) => {
      if (!paths.length) return;
      if (paths[0]!.toLowerCase().endsWith('.prismtransfer')) {
        try {
          // Someone else may have made it, so nothing it names is opened before the answer.
          const l = await call<Loaded>('load', { path: paths[0] });
          if (l.asks.length) {
            const text = 'If someone else sent you this saved transfer, go on only if you expected this.';
            if (!(await ask({ title: `Use ${base(paths[0]!)}?`, text, list: l.asks, yes: 'Use it', no: 'Cancel' }))) return;
          }
          if (!(await openAs(l.saved, true)) || !l.documents) return;
          // The answer is for this project only, so it counts for nothing once another file is opened.
          const me = turn.current;
          const list = await call<string[]>('documents', { input: l.saved.input });
          if (!list.length || me !== turn.current) return;
          const text = 'This saved transfer copies these files from this computer into the new project. Anyone who gets the new project can read them.';
          if (await ask({ title: 'Copy these files into the new project?', text, list, yes: 'Copy them', no: 'Leave them out' }) && me === turn.current) {
            setSaved((s) => s && { ...s, output: { ...s.output, outside_files: true } });
          }
        } catch (e) {
          setWrong(problem(e));
        }
        return;
      }
      await openAs(blank({ file: paths[0]!, ...(paths.length > 1 ? { more: paths.slice(1) } : {}) }), false);
    },
    [ask, openAs],
  );

  const choose = useCallback(async () => {
    const all = [...formats.flatMap((f) => f.exts), 'prismtransfer'];
    await openPaths(await pickFiles([...new Set(all)]));
  }, [formats, openPaths]);

  useEffect(() => {
    void call<Format[]>('formats').then(setFormats, (e) => setWrong(problem(e)));
  }, []);

  // The result takes the focus, so the keyboard and a screen reader are where the news is.
  useEffect(() => {
    if (done && !work) result.current?.focus();
  }, [done, work]);

  const blocked = useRef(false);
  blocked.current = busy || help !== null || exists !== null || question !== null;
  useEffect(() => {
    let off = () => {};
    let gone = false;
    void onDrop((p) => void (blocked.current || openPaths(p)), setOver).then((f) => (gone ? f() : (off = f)));
    return () => {
      gone = true;
      off();
    };
  }, [openPaths]);

  // The files the computer asked for: at the start and, on a Mac, later too. They wait until the window is free.
  const [asked, setAsked] = useState(0);
  const free = !blocked.current;
  useEffect(() => {
    if (free) void startup().then(openPaths);
  }, [free, asked, openPaths]);
  useEffect(() => {
    let off = () => {};
    let gone = false;
    const more = () => setAsked((n) => n + 1);
    void onOpened(more).then((f) => {
      if (gone) return f();
      off = f;
      more();
    });
    return () => {
      gone = true;
      off();
    };
  }, []);

  const edit: Edit = useCallback((change) => {
    setSaved((s) => s && change(s));
    setDone(null);
    setWrong(null);
    setSaid('');
  }, []);

  const to = saved?.output.format ?? '';
  const whole = (to === 'qdpx' || to === 'qdc') && info?.what !== 'table';
  const selectable = !!info && info.variables.length > 0 && !whole;
  /** What goes to the engine: a whole project or codebook is copied without a choice of variables and cases. */
  const sent = saved && !selectable ? { ...saved, variables: undefined, cases: undefined } : saved;
  const wire = sent && info && to && !work && !away && !done ? JSON.stringify(sent) : '';

  useEffect(() => {
    if (!wire) return;
    let live = true;
    const t = window.setTimeout(() => {
      call<Checked>('check', { saved: JSON.parse(wire) }).then(
        (c) => {
          if (!live) return;
          setChecked(c);
          setUnfit(null);
        },
        (e) => {
          if (!live || problem(e).kind === 'cancelled') return;
          setChecked(null);
          setUnfit(problem(e));
        },
      );
    }, 200);
    return () => {
      live = false;
      window.clearTimeout(t);
    };
  }, [wire]);

  const setFormat = async (id: string) => {
    // The same format changes nothing, so no new check would come to bring the note and the button back.
    if (!saved || id === to) return;
    const ext = formats.find((f) => f.id === id)?.ext ?? '';
    const file = own && saved.output.file ? saved.output.file.replace(/(\.[^.\\/]*)?$/, `.${ext}`) : await call<string>('place', { path: saved.input.file, to: id });
    setChecked(null);
    edit((s) => ({ ...s, output: { file, format: id } }));
  };

  const transfer = async (overwrite: boolean, file?: string) => {
    if (!sent || !to || busy) return;
    const s = file ? { ...sent, output: { ...sent.output, file } } : sent;
    setExists(null);
    setWork('Transferring');
    setWrong(null);
    try {
      const r = await call<Done | Exists>('transfer', { saved: s, overwrite });
      if ('exists' in r) {
        setExists(r);
      } else {
        if (file) setSaved((x) => x && { ...x, output: { ...x.output, file } });
        used(to);
        setDone(r);
      }
    } catch (e) {
      const p = problem(e);
      if (p.kind === 'cancelled') setSaid('Stopped. No new file was made, and your file is unchanged.');
      else setWrong(p);
    } finally {
      setWork('');
    }
  };

  const again = () => {
    turn.current++;
    setSaved(null);
    setInfo(null);
    setDone(null);
    setChecked(null);
    setWrong(null);
    setUnfit(null);
    setSaid('');
    window.setTimeout(() => document.getElementById('choose')?.focus(), 0);
  };

  const ready = !!checked && checked.questions.length === 0 && !busy;
  const keys = useRef<(e: KeyboardEvent) => void>(() => {});
  keys.current = (e) => {
    if (e.key === 'F1') {
      e.preventDefault();
      setHelp((h) => h ?? 'guide');
    } else if (blocked.current || !(e.ctrlKey || e.metaKey)) return;
    else if (e.key.toLowerCase() === 'o') {
      e.preventDefault();
      void choose();
    } else if (e.key === 'Enter' && ready && !done) {
      e.preventDefault();
      void transfer(false);
    }
  };
  useEffect(() => {
    const f = (e: KeyboardEvent) => keys.current(e);
    window.addEventListener('keydown', f);
    return () => window.removeEventListener('keydown', f);
  }, []);

  const targets = info ? [...info.targets, ...(saved?.codebook?.code && !info.targets.includes('qdc') ? ['qdc'] : [])] : [];
  const settle: Record<string, [string, NonNullable<Saved['choices']>]> = { names: ['Shorten them', { names: 'shorten' }], long_text: ['Cut the longer text', { long_text: 'cut' }] };
  const saveText = (text: string, at: string) => void pickSave('Save the details', at, 'txt', 'Text').then((p) => p && call('write_text', { path: p, text })).catch((e) => setWrong(problem(e)));

  return (
    <div className={`shell${over ? ' over' : ''}`}>
      <header>
        <img src={icon} alt="" width="26" height="26" />
        <h1>Prism Transfer</h1>
        <button type="button" onClick={() => setHelp(info?.format === 'sas7bdat' ? 'sas' : (info?.format ?? 'guide'))} aria-keyshortcuts="F1">
          Help
        </button>
      </header>
      <main>
        <section aria-labelledby="from">
          <h2 id="from">From</h2>
          <div className="card">
            <div className="row">
              <div className="grow">
                {info ? (
                  <>
                    <strong className="path" title={info.path}>
                      {info.name}
                      {(saved?.input.more?.length ?? 0) > 0 && ` and ${saved!.input.more!.length} more`}
                    </strong>
                    <div className="muted" role="status">
                      {info.noun}, {info.size}
                      {info.beside.length > 0 && info.what === 'table' && `, labels from ${info.beside.join(', ')}`}
                    </div>
                  </>
                ) : (
                  <span className="muted">Drop a file here, or choose one.</span>
                )}
              </div>
              <button type="button" id="choose" className={info ? '' : 'primary'} disabled={busy || !formats.length} onClick={() => void choose()} aria-keyshortcuts="Control+O">
                Choose file
              </button>
            </div>
            {info && info.sheets.length > 1 && (
              <label className="field">
                <span>{info.format === 'excel' ? 'Sheet' : 'Dataset'}</span>
                <select disabled={busy} value={info.sheet ?? ''} onChange={(e) => saved && void openAs({ ...saved, input: { ...saved.input, sheet: e.target.value }, variables: undefined, cases: undefined }, own)}>
                  {info.sheets.map((s) => (
                    <option key={s}>{s}</option>
                  ))}
                </select>
              </label>
            )}
          </div>
        </section>

        {info && saved && (
          <section aria-labelledby="to">
            <h2 id="to">To</h2>
            <div className="card">
              <FormatMenu label="New format" formats={formats.filter((f) => targets.includes(f.id))} recent={recent} value={to} set={(id) => void setFormat(id)} />
              {to && (
                <div className="row">
                  <span className="grow path" title={saved.output.file}>
                    Saves as {base(saved.output.file)} in {folderOf(saved.output.file) === folderOf(info.path) ? 'the same folder' : folderOf(saved.output.file)}
                  </span>
                  <button
                    type="button"
                    disabled={busy}
                    onClick={() => {
                      const f = formats.find((x) => x.id === to)!;
                      void pickSave('Save the new file as', saved.output.file, f.ext, f.name).then((p) => {
                        if (!p) return;
                        setOwn(true);
                        edit((s) => ({ ...s, output: { ...s.output, file: p } }));
                      });
                    }}
                  >
                    Change
                  </button>
                </div>
              )}
            </div>
          </section>
        )}

        {wrong && (
          <div className="notice lost" role="alert">
            <Sign is="lost" />
            <div>
              {wrong.unopened && <p>{wrong.unopened} was not opened.</p>}
              <p>{wrong.message}</p>
              {wrong.unopened && info && !work && <p>{base(info.path)} is still open, as it was.</p>}
            </div>
          </div>
        )}
        {unfit && !work && !done && (
          <div className="notice lost" role="alert">
            <Sign is="lost" />
            <div>{unfit.message}</div>
          </div>
        )}
        {said && (
          <div className="notice" role="status">
            <Sign is="info" />
            <div>{said}</div>
          </div>
        )}

        {work && <Working what={work} />}

        {info && !done && !work && checked && (
          <div className={`notice ${checked.questions.length ? 'changed' : ['ok', 'changed', 'lost'][checked.code]}`}>
            <Sign is={checked.questions.length ? 'changed' : ((['ok', 'changed', 'lost'] as const)[checked.code] ?? 'ok')} />
            <div role="status">
              {checked.questions.map((q) => (
                <div key={q.choice}>
                  <p>{q.message}</p>
                  {settle[q.choice] && (
                    <button type="button" onClick={() => edit((s) => ({ ...s, choices: { ...s.choices, ...settle[q.choice]![1] } }))}>
                      {settle[q.choice]![0]}
                    </button>
                  )}
                </div>
              ))}
              {!checked.questions.length && <p>{checked.sentence}</p>}
              {!checked.questions.length && checked.findings.length > 0 && (
                <Fold title={checked.code ? 'See what changes' : 'See more'}>
                  <Findings list={checked.findings} />
                </Fold>
              )}
            </div>
          </div>
        )}

        {info && !done && !work && (
          <button type="button" className="primary big" disabled={!ready} onClick={() => void transfer(false)} aria-keyshortcuts="Control+Enter">
            Transfer
          </button>
        )}

        {done && (
          <section className="notice ok result" aria-labelledby="result">
            <Sign is="ok" />
            <div>
              <h2 id="result" ref={result} tabIndex={-1}>
                {done.sentence}
              </h2>
              <p className="muted">
                {done.name}
                {done.beside.length > 0 && `, with ${done.beside.join(', ')} beside it`}
              </p>
              <div className="row">
                <button type="button" className="primary" onClick={() => void reveal().catch((e) => setWrong(problem(e)))}>
                  Open folder
                </button>
                <button type="button" onClick={again}>
                  Transfer another
                </button>
              </div>
              <Fold title="See details">
                <Findings list={done.findings} />
                {!done.findings.length && <p>Everything went across as it was.</p>}
                <button type="button" onClick={() => saveText(done.report, saved!.output.file.replace(/(\.[^.\\/]*)?$/, ' details.txt'))}>
                  Save details
                </button>
              </Fold>
            </div>
          </section>
        )}

        <Fold title="More options" className="more">
          <fieldset className="bare" disabled={work !== ''} key={info?.path ?? ''}>
            {info && saved && (
              <Fold title="Preview">
                <Preview saved={saved} />
              </Fold>
            )}
            {info && saved && selectable && (
              <>
                <Fold title="Variables" note={saved.variables ? 'changed' : undefined}>
                  <Variables info={info} saved={saved} edit={edit} />
                </Fold>
                <Fold title="Cases" note={saved.cases ? 'changed' : undefined}>
                  <Cases info={info} saved={saved} edit={edit} />
                </Fold>
              </>
            )}
            {info && saved && (
              <Fold title="Format settings">
                <Settings info={info} saved={saved} edit={edit} formats={formats} read={(i) => void openAs({ ...saved, input: { ...saved.input, ...i } }, own)} />
              </Fold>
            )}
            <Fold title="Folder">
              <Folder formats={formats} recent={recent} saved={saved ?? blank({ file: '' })} to={to || recent[0] || ''} used={used} busy={setAway} />
            </Fold>
            <Fold title="Saved transfers">
              <p className="muted">A saved transfer keeps the files, the format and every choice, so you can run it again. Double-click one to open it here.</p>
              <div className="row">
                <button
                  type="button"
                  disabled={!to}
                  onClick={() =>
                    void pickSave('Save this transfer', saved!.output.file.replace(/(\.[^.\\/]*)?$/, '.prismtransfer'), 'prismtransfer', 'Saved transfer')
                      .then(async (p) => {
                        if (!p) return;
                        await call('save', { path: p, saved: { ...sent!, variables: tidy(sent!.variables ?? {}), cases: tidy(sent!.cases ?? {}) } });
                        setSaid(`Saved as ${base(p)}.`);
                      })
                      .catch((e) => setWrong(problem(e)))
                  }
                >
                  Save this transfer
                </button>
                <button type="button" onClick={() => void pickFiles(['prismtransfer']).then((p) => openPaths(p.slice(0, 1)))}>
                  Open a saved transfer
                </button>
              </div>
            </Fold>
          </fieldset>
        </Fold>
      </main>

      {question && (
        <Modal key={question.title} title={question.title} close={() => question.answer(false)}>
          <p>{question.text}</p>
          <ul className="asked">
            {question.list.map((x) => (
              <li key={x}>{x}</li>
            ))}
          </ul>
          <div className="row">
            <button type="button" className="primary" onClick={() => question.answer(false)}>
              {question.no}
            </button>
            <button type="button" onClick={() => question.answer(true)}>
              {question.yes}
            </button>
          </div>
        </Modal>
      )}
      {exists && (
        <Modal title={exists.exists.length === 1 ? 'This file is already there' : 'These files are already there'} close={() => setExists(null)}>
          <p>{exists.exists.join(' and ')}</p>
          <div className="row">
            <button type="button" className="primary" onClick={() => void transfer(false, exists.offer)}>
              Save as {base(exists.offer)}
            </button>
            <button type="button" onClick={() => void transfer(true)}>
              Replace
            </button>
            <button type="button" onClick={() => setExists(null)}>
              Cancel
            </button>
          </div>
        </Modal>
      )}
      {help !== null && <Help close={() => setHelp(null)} theme={theme} setTheme={setTheme} version={version} start={help} />}
    </div>
  );
}
