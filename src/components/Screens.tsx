import React, { useEffect, useState } from "react";
import * as I from "@fluentui/react-icons";
import { THEMES, MODES, swatch, isDark, tint, themeById } from "../theme";
import { Button } from "@fluentui/react-components";
import { api } from "../api";
import { useApp, openPath, openDialog, saveSettings, updateDoc, type DocView } from "../store";
import { openFiles, newBlank, createFromImages, saveDoc, closeDoc, quitApp } from "../actions";
import { Thumb, selectThumb, dropPages } from "./LeftPanel";

function ago(t: number) {
  const s = (Date.now() - t) / 1000;
  if (s < 60) return "방금";
  if (s < 3600) return `${Math.floor(s / 60)}분 전`;
  if (s < 86400) return `${Math.floor(s / 3600)}시간 전`;
  const d = new Date(t);
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}

function RecentList({ limit }: { limit?: number }) {
  const recent = useApp((s) => s.settings.recent);
  if (!recent.length) return <div className="muted" style={{ padding: 14 }}>최근에 연 파일이 없습니다.</div>;
  return (
    <div className="recent">
      {recent.slice(0, limit ?? 30).map((r) => (
        <div key={r.path} className="row" onClick={() => openPath(r.path)} title={r.path}>
          <I.DocumentPdfRegular style={{ color: "#C62828", fontSize: 22, flex: "none" }} />
          <div style={{ minWidth: 0 }}>
            <div className="nm">{r.name}</div>
            <div className="pth">{r.path}</div>
          </div>
          <span className="tm">{ago(r.time)}</span>
          <Button size="small" appearance="subtle" icon={<I.DismissRegular />} title="목록에서 제거" onClick={(e) => { e.stopPropagation(); saveSettings({ recent: useApp.getState().settings.recent.filter((x) => x.path !== r.path) }); }} />
        </div>
      ))}
    </div>
  );
}

export function StartScreen() {
  const author = useApp((s) => s.settings.author);
  return (
    <div className="start">
      <div className="start-inner">
        <h1>{author ? `${author}님, 안녕하세요` : "PDF editor"}</h1>
        <div className="sub">PDF를 열거나 새로 만들어 보세요. 파일을 이 창으로 끌어다 놓아도 열립니다.</div>
        <div className="actions">
          <div className="card" onClick={openFiles}><I.FolderOpenRegular />PDF 열기</div>
          <div className="card" onClick={newBlank}><I.DocumentAddRegular />빈 PDF</div>
          <div className="card" onClick={createFromImages}><I.ImageAddRegular />이미지에서 생성</div>
          <div className="card" onClick={() => openDialog("merge")}><I.MergeRegular />PDF 병합</div>
          <div className="card" onClick={() => openDialog("compress")}><I.FolderZipRegular />PDF 압축</div>
        </div>
        <h2>최근 파일</h2>
        <RecentList limit={15} />
      </div>
    </div>
  );
}

export function Backstage() {
  const d = useApp((s) => (s.active != null ? s.docs[s.active] : null));
  const [page, setPage] = useState<"home" | "open" | "save" | "options" | "info">("home");
  const [ver, setVer] = useState("");
  useEffect(() => {
    api.appVersion().then(setVer).catch(() => {});
  }, []);
  const close = () => useApp.setState({ backstage: false });
  const act = (fn: () => unknown) => () => {
    close();
    fn();
  };
  return (
    <div className="backstage">
      <div className="bs-nav">
        <button onClick={close}><I.ArrowLeftRegular /> 돌아가기</button>
        <hr />
        <button className={page === "home" ? "on" : ""} onClick={() => setPage("home")}><I.HomeRegular /> 홈</button>
        <button onClick={act(newBlank)}><I.DocumentAddRegular /> 새로 만들기</button>
        <button className={page === "open" ? "on" : ""} onClick={() => setPage("open")}><I.FolderOpenRegular /> 열기</button>
        <hr />
        <button disabled={!d} onClick={act(() => saveDoc())}><I.SaveRegular /> 저장</button>
        <button disabled={!d} onClick={act(() => saveDoc(undefined, true))}><I.SaveEditRegular /> 다른 이름으로 저장</button>
        <button disabled={!d} className={page === "save" ? "on" : ""} onClick={() => setPage("save")}><I.DocumentArrowUpRegular /> 다른 버전으로 저장</button>
        <button disabled={!d} onClick={act(() => openDialog("print"))}><I.PrintRegular /> 인쇄</button>
        <button disabled={!d} onClick={act(() => openDialog("properties"))}><I.InfoRegular /> 파일 속성</button>
        <button disabled={!d} onClick={act(() => d && closeDoc(d.info.id))}><I.DismissRegular /> 닫기</button>
        <div style={{ flex: 1 }} />
        <button onClick={act(() => openDialog("identity"))}><I.PersonRegular /> ID 편집</button>
        <button className={page === "options" ? "on" : ""} onClick={() => setPage("options")}><I.SettingsRegular /> 옵션</button>
        <button className={page === "info" ? "on" : ""} onClick={() => setPage("info")}><I.InfoRegular /> 정보</button>
        <button onClick={quitApp}><I.ArrowExitRegular /> 끝내기</button>
      </div>
      <div className="bs-body">
        {page === "home" && (
          <>
            <h2>홈</h2>
            <div className="start" style={{ background: "none" }}>
              <div className="actions" style={{ display: "flex", gap: 14, marginBottom: 28 }}>
                <div className="card" onClick={act(openFiles)}><I.FolderOpenRegular />PDF 열기</div>
                <div className="card" onClick={act(newBlank)}><I.DocumentAddRegular />빈 PDF</div>
                <div className="card" onClick={act(createFromImages)}><I.ImageAddRegular />이미지에서 생성</div>
              </div>
              <h2 style={{ fontSize: 15 }}>최근 파일</h2>
              <div onClick={close}><RecentList limit={12} /></div>
            </div>
          </>
        )}
        {page === "open" && (
          <>
            <h2>열기</h2>
            <Button appearance="primary" icon={<I.FolderOpenRegular />} onClick={act(openFiles)} style={{ marginBottom: 18 }}>찾아보기…</Button>
            <div onClick={close}><RecentList /></div>
          </>
        )}
        {page === "save" && d && (
          <>
            <h2>다른 버전으로 저장</h2>
            <div className="muted" style={{ marginBottom: 14 }}>현재 문서 버전: PDF {d.info.version}</div>
            {[
              ["1.4", "투명도, 128bit 보안 지원"],
              ["1.5", "레이어, 압축 개체 스트림 지원"],
              ["1.6", "AES 보안 지원"],
              ["1.7", "ISO 32000-1 표준 (권장)"],
            ].map(([v, desc]) => (
              <div key={v} className="list-item" style={{ maxWidth: 520, borderRadius: 6 }} onClick={act(() => saveDoc(undefined, true, v))}>
                <I.DocumentPdfRegular style={{ fontSize: 22, color: "var(--t-7A5AC0)" }} />
                <div><b>PDF {v}</b><div className="muted">{desc}</div></div>
              </div>
            ))}
          </>
        )}
        {page === "options" && <OptionsPage />}
        {page === "info" && (
          <>
            <h2>정보</h2>
            <div style={{ display: "flex", gap: 18, alignItems: "center", marginBottom: 20 }}>
              <img src="/app-icon.png" width={64} height={64} alt="" />
              <div>
                <div style={{ fontSize: 20, fontWeight: 600, color: "var(--t-2A1B47)" }}>PDF editor</div>
                <div className="muted">버전 {ver}</div>
              </div>
            </div>
            <div style={{ lineHeight: 1.9, color: "var(--t-3B2D55)", maxWidth: 620 }}>
              PDF 처리 엔진: Rust (lopdf) · 렌더링: PDFium<br />
              화면: Microsoft Fluent UI · AI: ChatGPT · Claude · Gemini (각 서비스 웹 화면)<br />
              변환: Word·Excel·PowerPoint·한글(HWPX) 내장 변환기, Office·한글 → PDF는 설치된 프로그램 사용<br />
              OCR: Windows 내장 OCR · 암호: AES-256<br />
              Windows에 설치된 모든 글꼴을 텍스트 추가·주석·워터마크에 사용할 수 있습니다.
            </div>
          </>
        )}
      </div>
    </div>
  );
}

export function Organizer({ d }: { d: DocView }) {
  const size = useApp((s) => s.settings.ui.thumbSize);
  useEffect(() => {
    const h = (e: KeyboardEvent) => {
      if ((e.target as HTMLElement).tagName === "INPUT" || (e.target as HTMLElement).tagName === "TEXTAREA") return;
      if (e.key === "a" && (e.ctrlKey || e.metaKey)) {
        e.preventDefault();
        updateDoc(d.info.id, { selPages: d.info.pages.map((_, i) => i) });
      }
    };
    window.addEventListener("keydown", h);
    return () => window.removeEventListener("keydown", h);
  }, [d.info.id, d.info.pages.length]);
  return (
    <div className="organizer" onClick={(e) => { if (e.target === e.currentTarget) updateDoc(d.info.id, { selPages: [] }); }}>
      {d.info.pages.map((_, i) => (
        <Thumb key={i} d={d} page={i} width={size} horizontal selected={d.selPages.includes(i)} onClick={(e) => { selectThumb(d, i, e, false); updateDoc(d.info.id, { page: i }); }} />
      ))}
      <div
        data-thumb={d.info.pages.length}
        data-end="1"
        style={{ width: size, height: (size * 1.41), border: "2px dashed var(--t-CCBDEE)", borderRadius: 6, display: "grid", placeItems: "center", color: "var(--t-8B7AA8)", cursor: "pointer" }}
        onClick={() => openDialog("insert", { mode: "blank", at: d.info.pages.length })}
      >
        <div style={{ textAlign: "center" }}><I.AddRegular fontSize={28} /><div>페이지 추가</div></div>
      </div>
    </div>
  );
}


function OptionsPage() {
  const cur = useApp((s) => s.settings.theme);
  const mode = useApp((s) => s.settings.mode);
  const dark = isDark(mode);
  const t = themeById(cur);
  const pv = (d: boolean) => ({ bar: tint("#CBBCF0", t, d), side: tint("#F7F4FD", t, d), body: tint("#ECE8F4", t, d), ink: tint("#3B2D55", t, d) });
  return (
    <>
      <h2>옵션</h2>
      <h3 style={{ fontSize: 14, margin: "0 0 10px" }}>화면 모드</h3>
      <div className="mode-row">
        {MODES.map((m) => {
          const a = pv(m.id === "dark");
          const b = m.id === "system" ? pv(true) : a;
          return (
            <button key={m.id} className={"mode-card" + (mode === m.id ? " on" : "")} onClick={() => saveSettings({ mode: m.id })}>
              <span className="mode-pv">
                {[a, b].map((c, i) => (
                  <i key={i}>
                    <b style={{ background: c.bar }} />
                    <u style={{ background: i ? c.body : c.side, color: c.ink }} />
                  </i>
                ))}
              </span>
              <span>{m.name}</span>
              {mode === m.id && <I.CheckmarkCircleFilled className="theme-check" />}
            </button>
          );
        })}
      </div>
      <h3 style={{ fontSize: 14, margin: "0 0 10px" }}>테마 색</h3>
      <div className="theme-grid">
        {THEMES.map((th) => {
          const sw = swatch(th, dark);
          return (
            <button key={th.id} className={"theme-card" + (cur === th.id ? " on" : "")} onClick={() => saveSettings({ theme: th.id })} title={th.name}>
              <span className="theme-sw" style={{ background: sw.bar }}>
                <span style={{ background: sw.accent }} />
              </span>
              <span>{th.name}</span>
              {cur === th.id && <I.CheckmarkCircleFilled className="theme-check" />}
            </button>
          );
        })}
      </div>
      <div className="muted" style={{ marginTop: 10 }}>제목 표시줄, 리본, 버튼, 패널 색이 함께 바뀝니다. PDF 내용과 주석 색은 바뀌지 않습니다.</div>
    </>
  );
}
