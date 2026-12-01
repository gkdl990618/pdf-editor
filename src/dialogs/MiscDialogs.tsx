import React, { useEffect, useRef, useState } from "react";
import { Field, Input, Dropdown, Option, RadioGroup, Radio, Button, Checkbox, Switch, Tab, TabList, Dialog, DialogSurface, DialogBody, DialogTitle, DialogContent, DialogActions, MessageBar, MessageBarBody, Link } from "@fluentui/react-components";
import * as I from "@fluentui/react-icons";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api, errMsg, type Rect, type Pt, type StampModel } from "../api";
import { useApp, toast, saveSettings, closeDialog, getOpts, defaultStyle, type CustomStamp, type Signature } from "../store";
import { createAnnot, pickFiles, IMAGE_FILTER } from "../actions";
import { ColorPicker, FontPicker, SizeInput, mm, pt } from "../components/common";
import { StampPreview } from "../components/StampPreview";
import { MODELS } from "../components/Ribbon";
import { Dlg } from "./Dlg";

export function LinkDialog({ page, rect }: { page: number; rect: Rect }) {
  const d = useApp((s) => s.docs[s.active!]);
  const [type, setType] = useState("uri");
  const [uri, setUri] = useState("https://");
  const [target, setTarget] = useState("1");
  const [border, setBorder] = useState(false);
  const [color, setColor] = useState(getOpts("add-link").color);
  const [width, setWidth] = useState(1);
  const [dash, setDash] = useState(false);
  return (
    <Dlg title="링크 추가" okLabel="추가" onOk={async () => {
      if (type === "uri" && !/^(https?:\/\/|mailto:).+/.test(uri.trim())) { toast("http:// 또는 https://로 시작하는 주소를 입력하세요", "error"); return false; }
      const tp = Math.max(1, Math.min(d.info.pages.length, parseInt(target) || 1)) - 1;
      const id = await createAnnot(page, { kind: "link", rect, uri: type === "uri" ? uri.trim() : null, dest_page: type === "page" ? tp : null, border, color, width, dash, contents: type === "uri" ? uri.trim() : `${tp + 1}쪽으로 이동` });
      return !!id;
    }}>
      <Field label="동작">
        <RadioGroup layout="horizontal" value={type} onChange={(_, v) => setType(v.value)}><Radio value="uri" label="웹 페이지 열기" /><Radio value="page" label="페이지로 이동" /></RadioGroup>
      </Field>
      {type === "uri" ? (
        <Field label="웹 주소 (URL)"><Input value={uri} onChange={(_, v) => setUri(v.value)} /></Field>
      ) : (
        <Field label={`이동할 페이지 (1-${d.info.pages.length})`}><Input type="number" value={target} onChange={(_, v) => setTarget(v.value)} style={{ width: 100 }} /></Field>
      )}
      <Field label="외관">
        <div className="row">
          <Switch label="테두리 표시" checked={border} onChange={(_, v) => setBorder(!!v.checked)} />
          {border && (
            <>
              <ColorPicker value={color} onChange={(c) => setColor(c ?? "#1E88E5")} />
              <SizeInput value={width} min={0.5} max={6} step={0.5} onChange={setWidth} />
              <Checkbox label="점선" checked={dash} onChange={(_, v) => setDash(!!v.checked)} />
            </>
          )}
        </div>
      </Field>
    </Dlg>
  );
}

export function ApiKeyDialog() {
  const [key, setKey] = useState("");
  const [has, setHas] = useState<boolean | null>(null);
  const [testing, setTesting] = useState(false);
  const [msg, setMsg] = useState<{ ok: boolean; text: string } | null>(null);
  const model = useApp((s) => s.settings.claude.model);
  useEffect(() => {
    api.hasApiKey().then(setHas);
  }, []);
  const test = async () => {
    setTesting(true);
    setMsg(null);
    try {
      const r = await api.claudeTest(model);
      setMsg({ ok: true, text: `${r} (${MODELS.find((m) => m.id === model)?.label ?? model})` });
    } catch (e) {
      setMsg({ ok: false, text: errMsg(e) });
    } finally {
      setTesting(false);
    }
  };
  return (
    <Dlg title="Claude API 키 설정" width={540} okLabel="저장" okDisabled={!key.trim()} onOk={async () => {
      try {
        await api.setApiKey(key.trim());
        setHas(true);
        setKey("");
        toast("API 키를 저장했습니다", "success");
        await test();
        return false;
      } catch (e) {
        toast(errMsg(e), "error");
        return false;
      }
    }}>
      <div style={{ lineHeight: 1.7, marginBottom: 12 }}>
        요약·번역 기능은 Anthropic의 Claude API를 사용합니다. Claude 구독과는 별개로 API 키가 필요하며, 사용한 만큼 요금이 부과됩니다.
        <br />
        <Link onClick={() => openUrl("https://console.anthropic.com/settings/keys")}>console.anthropic.com</Link>에서 결제 수단을 등록한 뒤 키를 발급받아 붙여 넣으세요.
      </div>
      <div style={{ marginBottom: 10 }}>
        현재 상태: {has == null ? "확인 중" : has ? <b style={{ color: "#2E7D32" }}>키가 저장되어 있음</b> : <b style={{ color: "#B3261E" }}>키 없음</b>}
      </div>
      <Field label="API 키 (sk-ant-로 시작)"><Input type="password" value={key} onChange={(_, v) => setKey(v.value)} placeholder={has ? "새 키로 바꾸려면 입력" : "sk-ant-..."} /></Field>
      <div className="muted" style={{ marginBottom: 10 }}>키는 Windows 자격 증명 관리자에 암호화되어 저장되며 파일이나 GitHub에 남지 않습니다.</div>
      {msg && <MessageBar intent={msg.ok ? "success" : "error"} style={{ marginBottom: 8 }}><MessageBarBody>{msg.text}</MessageBarBody></MessageBar>}
      <div className="row">
        <Button icon={<I.PlugConnectedRegular />} disabled={!has || testing} onClick={test}>{testing ? "확인 중…" : "연결 테스트"}</Button>
        <Button icon={<I.DeleteRegular />} disabled={!has} onClick={async () => { await api.deleteApiKey(); setHas(false); setMsg(null); toast("API 키를 삭제했습니다"); }}>키 삭제</Button>
      </div>
    </Dlg>
  );
}

export function IdentityDialog() {
  const s = useApp((x) => x.settings);
  const [v, setV] = useState({ author: s.author, company: s.company, dept: s.dept, position: s.position });
  return (
    <Dlg title="ID 편집" okLabel="저장" onOk={() => { saveSettings(v); toast("저장했습니다", "success"); }}>
      <div className="muted" style={{ marginBottom: 10 }}>주석의 작성자, 동적 스탬프, 디지털 스탬프(인장)에 사용됩니다.</div>
      <Field label="이름"><Input value={v.author} onChange={(_, x) => setV({ ...v, author: x.value })} /></Field>
      <Field label="회사 / 소속"><Input value={v.company} onChange={(_, x) => setV({ ...v, company: x.value })} /></Field>
      <Field label="부서"><Input value={v.dept} onChange={(_, x) => setV({ ...v, dept: x.value })} /></Field>
      <Field label="직위"><Input value={v.position} onChange={(_, x) => setV({ ...v, position: x.value })} /></Field>
    </Dlg>
  );
}

export function MeasureDialog() {
  const m = useApp((s) => s.settings.measure);
  const [v, setV] = useState(m);
  const units = ["mm", "cm", "in", "pt"];
  const realUnits = ["mm", "cm", "m", "km", "in", "ft", "pt"];
  return (
    <Dlg title="측정 설정" okLabel="저장" onOk={() => saveSettings({ measure: v })}>
      <Field label="축척 (도면의 길이 = 실제 길이)">
        <div className="row">
          <Input type="number" style={{ width: 80 }} value={String(v.from_value)} onChange={(_, x) => setV({ ...v, from_value: parseFloat(x.value) || 1 })} />
          <Dropdown style={{ minWidth: 70 }} value={v.from_unit} selectedOptions={[v.from_unit]} onOptionSelect={(_, x) => setV({ ...v, from_unit: x.optionValue as string })}>{units.map((u) => <Option key={u} value={u}>{u}</Option>)}</Dropdown>
          <span>=</span>
          <Input type="number" style={{ width: 80 }} value={String(v.to_value)} onChange={(_, x) => setV({ ...v, to_value: parseFloat(x.value) || 1 })} />
          <Dropdown style={{ minWidth: 70 }} value={v.to_unit} selectedOptions={[v.to_unit]} onOptionSelect={(_, x) => setV({ ...v, to_unit: x.optionValue as string })}>{realUnits.map((u) => <Option key={u} value={u}>{u}</Option>)}</Dropdown>
        </div>
      </Field>
      <div className="muted" style={{ marginBottom: 10 }}>예: 도면의 1 cm가 실제 1 m라면 "1 cm = 1 m". 현미경 이미지라면 스케일바 길이에 맞춰 설정하세요.</div>
      <div className="row">
        <Field label="소수점 자리"><Input type="number" style={{ width: 70 }} value={String(v.precision)} onChange={(_, x) => setV({ ...v, precision: Math.max(0, Math.min(6, parseInt(x.value) || 0)) })} /></Field>
        <Field label="레이블 (값 앞에 표시)"><Input style={{ width: 160 }} value={v.label} onChange={(_, x) => setV({ ...v, label: x.value })} placeholder="예: 길이" /></Field>
      </div>
    </Dlg>
  );
}

export function StampCreateDialog({ mode }: { mode: "image" | "dynamic" }) {
  const [name, setName] = useState("");
  const [category, setCategory] = useState("사용자 지정");
  const [image, setImage] = useState<string | null>(null);
  const [aspect, setAspect] = useState(2);
  const [wmm, setWmm] = useState(40);
  const [wta, setWta] = useState(true);
  const [text, setText] = useState("승인");
  const [sub, setSub] = useState("{name} · {date}");
  const [color, setColor] = useState("#1565C0");
  const [shape, setShape] = useState("round");
  const [family, setFamily] = useState("Malgun Gothic");
  const model: StampModel = mode === "image"
    ? { kind: "image", text: "", sub: "", color: "#000000", image, paths: [], stroke: 0, shape: "none", white_to_alpha: wta, style: null }
    : { kind: "dynamic", text, sub, color, paths: [], stroke: 0, shape, white_to_alpha: false, style: { ...defaultStyle, family, bold: true } };
  const w = pt(wmm);
  const h = mode === "image" ? w / aspect : w * (shape === "circle" ? 1 : 0.36);
  return (
    <Dlg title={mode === "image" ? "사용자 지정 스탬프 만들기" : "사용자 지정 동적 스탬프 만들기"} okLabel="만들기" onOk={async () => {
      if (mode === "image" && !image) { toast("이미지를 선택하세요", "error"); return false; }
      if (!name.trim()) { toast("이름을 입력하세요", "error"); return false; }
      let m = model;
      if (mode === "image" && image) m = { ...model, image: await api.storeAsset(image) };
      const st: CustomStamp = { id: crypto.randomUUID(), name: name.trim(), category: category.trim() || "사용자 지정", w, h, model: m };
      saveSettings({ stamps: [...useApp.getState().settings.stamps, st] });
      toast("스탬프를 만들었습니다. [스탬프] 메뉴에서 사용할 수 있습니다.", "success");
    }}>
      {mode === "image" ? (
        <>
          <Field label="이미지">
            <div className="row"><Input value={image ?? ""} readOnly style={{ flex: 1 }} /><Button onClick={async () => { const f = await pickFiles(IMAGE_FILTER, false); if (f[0]) { setImage(f[0]); const [iw, ih] = await api.imageSize(f[0]); setAspect(iw / ih); if (!name) setName(f[0].split(/[\\/]/).pop()!.replace(/\.[^.]+$/, "")); } }}>찾아보기</Button></div>
          </Field>
          <Checkbox label="흰색 배경을 투명하게 (도장·서명 이미지에 권장)" checked={wta} onChange={(_, v) => setWta(!!v.checked)} />
        </>
      ) : (
        <>
          <Field label="내용"><Input value={text} onChange={(_, v) => setText(v.value)} /></Field>
          <Field label="두 번째 줄 ({name}=이름, {date}=날짜·시간, {company}=회사, {dept}=부서)"><Input value={sub} onChange={(_, v) => setSub(v.value)} /></Field>
          <div className="row" style={{ marginBottom: 10 }}>
            <span className="muted">색</span><ColorPicker value={color} onChange={(c) => setColor(c ?? "#1565C0")} />
            <span className="muted">모양</span>
            <Dropdown style={{ minWidth: 110 }} value={{ round: "둥근 사각형", rect: "사각형", circle: "원형", none: "테두리 없음" }[shape]} selectedOptions={[shape]} onOptionSelect={(_, v) => setShape(v.optionValue as string)}>
              <Option value="round">둥근 사각형</Option><Option value="rect">사각형</Option><Option value="circle">원형</Option><Option value="none">테두리 없음</Option>
            </Dropdown>
          </div>
          <Field label="글꼴"><FontPicker value={family} onChange={setFamily} /></Field>
        </>
      )}
      <div className="row">
        <Field label="이름"><Input value={name} onChange={(_, v) => setName(v.value)} /></Field>
        <Field label="범주"><Input value={category} onChange={(_, v) => setCategory(v.value)} /></Field>
        <Field label="너비 (mm)"><Input type="number" style={{ width: 80 }} value={String(wmm)} onChange={(_, v) => setWmm(Math.max(5, parseFloat(v.value) || 40))} /></Field>
      </div>
      <div style={{ padding: 10, background: "#F7F4FD", borderRadius: 6, display: "flex", justifyContent: "center" }}>
        <StampPreview c={{ name, w, h, model }} width={220} />
      </div>
    </Dlg>
  );
}

export function StampManageDialog() {
  const stamps = useApp((s) => s.settings.stamps);
  return (
    <Dlg title="스탬프 관리" hideOk>
      {stamps.length === 0 && <div className="muted">만든 스탬프가 없습니다.</div>}
      {stamps.map((s) => (
        <div key={s.id} className="list-item" style={{ cursor: "default" }}>
          <div style={{ width: 120, display: "flex", justifyContent: "center" }}><StampPreview c={s} width={110} /></div>
          <Input size="small" value={s.name} onChange={(_, v) => saveSettings({ stamps: stamps.map((x) => (x.id === s.id ? { ...x, name: v.value } : x)) })} style={{ flex: 1 }} />
          <Input size="small" value={s.category} onChange={(_, v) => saveSettings({ stamps: stamps.map((x) => (x.id === s.id ? { ...x, category: v.value } : x)) })} style={{ width: 100 }} />
          <Button size="small" appearance="subtle" icon={<I.DeleteRegular />} onClick={() => saveSettings({ stamps: stamps.filter((x) => x.id !== s.id) })} />
        </div>
      ))}
    </Dlg>
  );
}

export function SignatureDialog() {
  const [tab, setTab] = useState<"draw" | "type" | "upload">("draw");
  const [color, setColor] = useState("#0D1B5E");
  const [paths, setPaths] = useState<Pt[][]>([]);
  const [text, setText] = useState(useApp.getState().settings.author || "");
  const [family, setFamily] = useState(() => {
    const fonts = useApp.getState().fonts.map((f) => f.name);
    return ["Segoe Script", "Gabriola", "Ink Free", "Malgun Gothic"].find((f) => fonts.includes(f)) ?? "Malgun Gothic";
  });
  const [image, setImage] = useState<string | null>(null);
  const [aspect, setAspect] = useState(3);
  const [name, setName] = useState("내 서명");
  const W = 460, H = 160;
  const canvas = useRef<SVGSVGElement>(null);
  const drawing = useRef<Pt[] | null>(null);
  const [, force] = useState(0);
  const toPt = (e: React.PointerEvent): Pt => {
    const r = canvas.current!.getBoundingClientRect();
    return [(e.clientX - r.left) / r.width, (e.clientY - r.top) / r.height];
  };
  const build = async (): Promise<Signature | null> => {
    if (tab === "draw") {
      if (!paths.length) return null;
      // crop to the drawn area
      const all = paths.flat();
      const x0 = Math.min(...all.map((p) => p[0])), x1 = Math.max(...all.map((p) => p[0]));
      const y0 = Math.min(...all.map((p) => p[1])), y1 = Math.max(...all.map((p) => p[1]));
      const pw = Math.max(0.02, x1 - x0), ph = Math.max(0.02, y1 - y0);
      const pad = 0.04;
      const norm = paths.map((p) => p.map((q) => [(q[0] - x0 + pad) / (pw + 2 * pad), (q[1] - y0 + pad) / (ph + 2 * pad)] as Pt));
      const ar = ((pw + 2 * pad) * W) / ((ph + 2 * pad) * H);
      const w = 140;
      return { id: crypto.randomUUID(), name, w, h: w / ar, model: { kind: "drawn", text: "", sub: "", color, paths: norm, stroke: 0, shape: "none", white_to_alpha: false, style: null } };
    }
    if (tab === "type") {
      if (!text.trim()) return null;
      const w = Math.max(80, text.length * 22);
      return { id: crypto.randomUUID(), name, w, h: 40, model: { kind: "typed", text, sub: "", color, paths: [], stroke: 0, shape: "none", white_to_alpha: false, style: { ...defaultStyle, family } } };
    }
    if (!image) return null;
    const stored = await api.storeAsset(image);
    const w = 140;
    return { id: crypto.randomUUID(), name, w, h: w / aspect, model: { kind: "image", text: "", sub: "", color: "#000000", image: stored, paths: [], stroke: 0, shape: "none", white_to_alpha: true, style: null } };
  };
  return (
    <Dlg title="서명 만들기" width={560} okLabel="저장" onOk={async () => {
      const s = await build();
      if (!s) { toast("서명을 입력하세요", "error"); return false; }
      saveSettings({ signatures: [...useApp.getState().settings.signatures, s] });
      toast("서명을 저장했습니다. [서명] 메뉴에서 선택해 넣을 수 있습니다.", "success");
    }}>
      <TabList selectedValue={tab} onTabSelect={(_, v) => setTab(v.value as "draw" | "type" | "upload")} style={{ marginBottom: 10 }}>
        <Tab value="draw" icon={<I.PenRegular />}>그리기</Tab>
        <Tab value="type" icon={<I.KeyboardRegular />}>입력하기</Tab>
        <Tab value="upload" icon={<I.ImageRegular />}>업로드</Tab>
      </TabList>
      {tab === "draw" && (
        <>
          <svg
            ref={canvas}
            className="sig-pad"
            width={W}
            height={H}
            onPointerDown={(e) => { (e.target as Element).setPointerCapture(e.pointerId); drawing.current = [toPt(e)]; force((x) => x + 1); }}
            onPointerMove={(e) => { if (drawing.current) { drawing.current.push(toPt(e)); force((x) => x + 1); } }}
            onPointerUp={() => { if (drawing.current && drawing.current.length > 1) setPaths([...paths, drawing.current]); drawing.current = null; }}
          >
            {[...paths, ...(drawing.current ? [drawing.current] : [])].map((p, i) => (
              <polyline key={i} points={p.map((q) => `${q[0] * W},${q[1] * H}`).join(" ")} fill="none" stroke={color} strokeWidth={3} strokeLinecap="round" strokeLinejoin="round" />
            ))}
            {!paths.length && !drawing.current && <text x={W / 2} y={H / 2} textAnchor="middle" fill="#B8AACF" fontSize={14}>여기에 마우스나 펜으로 서명하세요</text>}
          </svg>
          <div className="row" style={{ marginTop: 6 }}>
            <Button size="small" icon={<I.ArrowUndoRegular />} disabled={!paths.length} onClick={() => setPaths(paths.slice(0, -1))}>한 획 취소</Button>
            <Button size="small" icon={<I.DeleteRegular />} disabled={!paths.length} onClick={() => setPaths([])}>지우기</Button>
          </div>
        </>
      )}
      {tab === "type" && (
        <>
          <Field label="서명 텍스트"><Input value={text} onChange={(_, v) => setText(v.value)} /></Field>
          <Field label="글꼴"><FontPicker value={family} onChange={setFamily} width={260} /></Field>
          <div style={{ height: 90, border: "1px dashed #CCBDEE", borderRadius: 8, display: "grid", placeItems: "center", fontFamily: `"${family}"`, fontSize: 40, color }}>{text}</div>
        </>
      )}
      {tab === "upload" && (
        <>
          <div className="row"><Input value={image ?? ""} readOnly style={{ flex: 1 }} placeholder="서명 이미지 (흰 배경은 자동으로 투명 처리)" /><Button onClick={async () => { const f = await pickFiles(IMAGE_FILTER, false); if (f[0]) { setImage(f[0]); const [iw, ih] = await api.imageSize(f[0]); setAspect(iw / ih); } }}>찾아보기</Button></div>
        </>
      )}
      <div className="row" style={{ marginTop: 10 }}>
        {tab !== "upload" && <><span className="muted">색</span><ColorPicker value={color} onChange={(c) => setColor(c ?? "#000000")} /></>}
        <Field label="이름" style={{ marginLeft: "auto" }}><Input value={name} onChange={(_, v) => setName(v.value)} /></Field>
      </div>
    </Dlg>
  );
}

export function SignatureManageDialog() {
  const sigs = useApp((s) => s.settings.signatures);
  return (
    <Dlg title="서명 관리" hideOk>
      {sigs.map((s) => (
        <div key={s.id} className="list-item" style={{ cursor: "default" }}>
          <div style={{ width: 180, display: "flex", justifyContent: "center" }}><StampPreview c={s} width={170} /></div>
          <Input size="small" value={s.name} onChange={(_, v) => saveSettings({ signatures: sigs.map((x) => (x.id === s.id ? { ...x, name: v.value } : x)) })} style={{ flex: 1 }} />
          <Button size="small" appearance="subtle" icon={<I.DeleteRegular />} onClick={() => saveSettings({ signatures: sigs.filter((x) => x.id !== s.id) })} />
        </div>
      ))}
    </Dlg>
  );
}

export function ConfirmHost() {
  const req = useApp((s) => s.confirmReq);
  if (!req) return null;
  const done = (v: string) => {
    useApp.setState({ confirmReq: null });
    req.resolve(v);
  };
  return (
    <Dialog open onOpenChange={(_, d) => { if (!d.open) done("cancel"); }}>
      <DialogSurface style={{ maxWidth: 440 }}>
        <DialogBody>
          <DialogTitle>{req.title}</DialogTitle>
          <DialogContent style={{ whiteSpace: "pre-wrap", wordBreak: "break-all" }}>{req.message}</DialogContent>
          <DialogActions>
            {req.buttons.map((b) => (
              <Button key={b.value} appearance={b.primary ? "primary" : "secondary"} onClick={() => done(b.value)}>{b.label}</Button>
            ))}
          </DialogActions>
        </DialogBody>
      </DialogSurface>
    </Dialog>
  );
}

export { closeDialog, mm };
