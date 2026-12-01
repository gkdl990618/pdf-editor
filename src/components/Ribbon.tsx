import React from "react";
import { Menu, MenuTrigger, MenuPopover, MenuList, MenuItem, MenuDivider, MenuGroup, MenuGroupHeader, Tooltip, Dropdown, Option, ToggleButton, Slider } from "@fluentui/react-components";
import * as I from "@fluentui/react-icons";
import { useApp, setTool, getOpts, setOpts, activeDoc, updateDoc, openDialog, toast, saveSettings, AI_PROVIDERS, type Tool, type StampChoice, type AiProvider } from "../store";
import {
  zoomStep, fit, setZoom, rotateView, readingMode, toggleFullscreen, rotateSelected, deleteSelectedPages, askClaude, pickFiles, IMAGE_FILTER,
  copySelection, edit, selectedPagesOrCurrent, createFromImages,
} from "../actions";
import { api } from "../api";
import { ColorPicker, OpacitySlider, SizeInput, StyleEditor } from "./common";
import { STAMP_GROUPS, sealStamp } from "../stamps";
import { StampPreview } from "./StampPreview";

type BtnProps = { icon: React.ReactElement; label: string; onClick?: () => void; large?: boolean; disabled?: boolean; on?: boolean; title?: string; chevron?: boolean };

function Btn({ icon, label, onClick, large, disabled, on, title, chevron }: BtnProps) {
  const b = (
    <button className={`rbtn ${large ? "large" : "small"} ${on ? "on" : ""}`} onClick={onClick} disabled={disabled}>
      {icon}
      <span className="lbl">{label}</span>
      {chevron && <I.ChevronDownRegular className="chev" />}
    </button>
  );
  return title ? (
    <Tooltip content={title} relationship="description" positioning="below" withArrow>
      {b}
    </Tooltip>
  ) : (
    b
  );
}

type Item = { label: string; onClick?: () => void; disabled?: boolean; icon?: React.ReactElement; divider?: boolean; header?: string };

function MenuBtn({ icon, label, large, items, on, children, title }: { icon: React.ReactElement; label: string; large?: boolean; items?: Item[]; on?: boolean; children?: React.ReactNode; title?: string }) {
  return (
    <Menu positioning="below-start">
      <MenuTrigger disableButtonEnhancement>
        <span style={{ display: "inline-flex" }}>
          <Btn icon={icon} label={label} large={large} on={on} chevron title={title} />
        </span>
      </MenuTrigger>
      <MenuPopover>
        {children ?? (
          <MenuList>
            {items?.map((it, i) =>
              it.divider ? (
                <MenuDivider key={i} />
              ) : it.header ? (
                <MenuGroupHeader key={i}>{it.header}</MenuGroupHeader>
              ) : (
                <MenuItem key={i} icon={it.icon} disabled={it.disabled} onClick={it.onClick}>
                  {it.label}
                </MenuItem>
              ),
            )}
          </MenuList>
        )}
      </MenuPopover>
    </Menu>
  );
}

function Group({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    <div className="rgroup">
      <div className="items">{children}</div>
      <div className="glabel">{label}</div>
    </div>
  );
}

const Col = ({ children }: { children: React.ReactNode }) => <div className="rcol">{children}</div>;

function ToolBtn({ tool, icon, label, large, title }: { tool: Tool; icon: React.ReactElement; label: string; large?: boolean; title?: string }) {
  const cur = useApp((s) => s.tool);
  const hasDoc = useApp((s) => s.active != null);
  return <Btn icon={icon} label={label} large={large} on={cur === tool} disabled={!hasDoc} title={title} onClick={() => setTool(cur === tool ? "select" : tool)} />;
}

const MARKUP = new Set(["highlight", "area", "underline", "strikeout", "squiggly", "caret"]);
const SHAPES = new Set(["square", "circle", "polygon"]);
const LINES = new Set(["line", "arrow", "polyline", "distance", "perimeter", "area_measure", "ink"]);
const TEXTS = new Set(["typewriter", "textbox", "callout", "add-text"]);
const ARROWS = ["None", "OpenArrow", "ClosedArrow", "Circle", "Square", "Diamond", "Butt", "Slash"];
const ARROW_LABEL: Record<string, string> = { None: "없음", OpenArrow: "열린 화살표", ClosedArrow: "닫힌 화살표", Circle: "원", Square: "사각형", Diamond: "마름모", Butt: "직각선", Slash: "사선" };

function ToolOptions() {
  const tool = useApp((s) => s.tool);
  useApp((s) => s.opts[s.tool]);
  if (tool === "select" || tool === "hand" || tool === "crop" || tool === "zoom-area" || tool === "screenshot" || tool === "add-link" || tool === "add-image" || tool === "file" || tool === "edit-text" || tool === "form-text" || tool === "form-check") return null;
  const o = getOpts(tool);
  const set = (p: Parameters<typeof setOpts>[1]) => setOpts(tool, p);
  if (tool === "eraser")
    return (
      <Group label="지우개 설정">
        <div className="row" style={{ gap: 6, marginTop: 6 }}>
          <span className="muted">크기</span>
          <Slider size="small" min={4} max={60} value={o.eraserSize} onChange={(_, d) => set({ eraserSize: d.value })} style={{ width: 120 }} />
          <span className="muted">{o.eraserSize}pt</span>
        </div>
      </Group>
    );
  if (tool === "stamp")
    return (
      <Group label="스탬프 설정">
        <div style={{ marginTop: 4 }}>
          <div className="muted" style={{ marginBottom: 4 }}>{o.stamp ? `선택: ${o.stamp.name}` : "스탬프를 선택하세요"}</div>
          <div className="row" style={{ gap: 6 }}><span className="muted">불투명도</span><OpacitySlider value={o.opacity} onChange={(v) => set({ opacity: v })} /></div>
        </div>
      </Group>
    );
  return (
    <Group label="도구 설정">
      <div style={{ display: "flex", flexDirection: "column", gap: 4, marginTop: 2 }}>
        <div className="row" style={{ gap: 6 }}>
          {!TEXTS.has(tool) || tool !== "add-text" ? (
            <>
              <span className="muted">{TEXTS.has(tool) ? "테두리" : "색"}</span>
              <ColorPicker value={o.color} onChange={(c) => set({ color: c ?? "#000000" })} />
            </>
          ) : null}
          {(SHAPES.has(tool) || tool === "textbox" || tool === "callout") && (
            <>
              <span className="muted">채우기</span>
              <ColorPicker value={o.fill} allowNone onChange={(c) => set({ fill: c })} />
            </>
          )}
          {(SHAPES.has(tool) || LINES.has(tool) || tool === "textbox" || tool === "callout") && (
            <>
              <span className="muted">두께</span>
              <SizeInput value={o.width} min={0} max={30} step={0.5} width={64} onChange={(v) => set({ width: v })} />
            </>
          )}
          {(SHAPES.has(tool) || ["line", "arrow", "polyline", "textbox"].includes(tool)) && (
            <ToggleButton size="small" checked={o.dash} onClick={() => set({ dash: !o.dash })}>점선</ToggleButton>
          )}
        </div>
        {(MARKUP.has(tool) || SHAPES.has(tool) || LINES.has(tool) || tool === "note") && (
          <div className="row" style={{ gap: 6 }}>
            <span className="muted">불투명도</span>
            <OpacitySlider value={o.opacity} onChange={(v) => set({ opacity: v })} />
          </div>
        )}
        {(tool === "line" || tool === "arrow") && (
          <div className="row" style={{ gap: 6 }}>
            <span className="muted">시작</span>
            <Dropdown size="small" style={{ minWidth: 100 }} value={ARROW_LABEL[o.startArrow]} selectedOptions={[o.startArrow]} onOptionSelect={(_, d) => set({ startArrow: d.optionValue as string })}>
              {ARROWS.map((a) => <Option key={a} value={a}>{ARROW_LABEL[a]}</Option>)}
            </Dropdown>
            <span className="muted">끝</span>
            <Dropdown size="small" style={{ minWidth: 100 }} value={ARROW_LABEL[tool === "arrow" && o.endArrow === "None" ? "OpenArrow" : o.endArrow]} selectedOptions={[o.endArrow]} onOptionSelect={(_, d) => set({ endArrow: d.optionValue as string })}>
              {ARROWS.map((a) => <Option key={a} value={a}>{ARROW_LABEL[a]}</Option>)}
            </Dropdown>
          </div>
        )}
        {TEXTS.has(tool) && <StyleEditor compact value={o.style} onChange={(st) => set({ style: st })} />}
      </div>
    </Group>
  );
}

function StampMenu() {
  const settings = useApp((s) => s.settings);
  const hasDoc = useApp((s) => s.active != null);
  const choose = (c: StampChoice) => {
    setOpts("stamp", { stamp: c });
    setTool("stamp");
    toast(`'${c.name}' 스탬프: 문서를 클릭하거나 드래그하여 추가하세요`);
  };
  const categories = Array.from(new Set(settings.stamps.map((s) => s.category || "사용자 지정")));
  return (
    <Menu positioning="below-start">
      <MenuTrigger disableButtonEnhancement>
        <span style={{ display: "inline-flex" }}><Btn icon={<I.CertificateRegular />} label="스탬프" large chevron on={useApp.getState().tool === "stamp"} /></span>
      </MenuTrigger>
      <MenuPopover style={{ width: 360, maxWidth: "none", maxHeight: 560, overflowY: "auto", overflowX: "hidden" }}>
        {STAMP_GROUPS.map((g) => (
          <MenuGroup key={g.name}>
            <MenuGroupHeader>{g.name}</MenuGroupHeader>
            <div className="stamp-gallery">
              {g.items.map((c) => (
                <button key={c.name} disabled={!hasDoc} onClick={() => choose(c)} title={c.name}>
                  <StampPreview c={c} width={140} />
                </button>
              ))}
            </div>
          </MenuGroup>
        ))}
        <MenuGroup>
          <MenuGroupHeader>디지털 스탬프</MenuGroupHeader>
          <div className="stamp-gallery">
            {[sealStamp(settings.author || "인", "circle"), sealStamp(settings.author || "인", "rect")].map((c) => (
              <button key={c.name} disabled={!hasDoc} onClick={() => choose(c)} title={c.name}>
                <StampPreview c={c} width={56} />
              </button>
            ))}
          </div>
        </MenuGroup>
        {categories.map((cat) => (
          <MenuGroup key={cat}>
            <MenuGroupHeader>{cat}</MenuGroupHeader>
            <div className="stamp-gallery">
              {settings.stamps.filter((s) => (s.category || "사용자 지정") === cat).map((c) => (
                <button key={c.id} disabled={!hasDoc} onClick={() => choose(c)} title={c.name}>
                  <StampPreview c={c} width={150} />
                </button>
              ))}
            </div>
          </MenuGroup>
        ))}
        <MenuDivider />
        <MenuList>
          <MenuItem icon={<I.AddRegular />} onClick={() => openDialog("stamp-create", { mode: "image" })}>사용자 지정 스탬프 만들기</MenuItem>
          <MenuItem icon={<I.AddRegular />} onClick={() => openDialog("stamp-create", { mode: "dynamic" })}>사용자 지정 동적 스탬프 만들기</MenuItem>
          <MenuItem icon={<I.SettingsRegular />} onClick={() => openDialog("stamp-manage")}>스탬프 관리</MenuItem>
          <MenuItem icon={<I.PersonRegular />} onClick={() => openDialog("identity")}>ID 편집</MenuItem>
        </MenuList>
      </MenuPopover>
    </Menu>
  );
}

function SignatureMenu() {
  const sigs = useApp((s) => s.settings.signatures);
  const hasDoc = useApp((s) => s.active != null);
  return (
    <Menu positioning="below-start">
      <MenuTrigger disableButtonEnhancement>
        <span style={{ display: "inline-flex" }}><Btn icon={<I.SignatureRegular />} label="서명" large chevron /></span>
      </MenuTrigger>
      <MenuPopover style={{ width: 320, maxWidth: "none" }}>
        {sigs.length > 0 && (
          <div className="stamp-gallery" style={{ gridTemplateColumns: "1fr" }}>
            {sigs.map((c) => (
              <button key={c.id} disabled={!hasDoc} onClick={() => { setOpts("stamp", { stamp: c }); setTool("stamp"); toast("서명을 넣을 위치를 클릭하거나 드래그하세요"); }}>
                <StampPreview c={c} width={200} />
              </button>
            ))}
          </div>
        )}
        {sigs.length === 0 && <div className="muted" style={{ padding: 10 }}>저장된 서명이 없습니다.</div>}
        <MenuDivider />
        <MenuList>
          <MenuItem icon={<I.AddRegular />} onClick={() => openDialog("signature")}>서명 만들기</MenuItem>
          <MenuItem icon={<I.SettingsRegular />} disabled={!sigs.length} onClick={() => openDialog("signature-manage")}>서명 관리</MenuItem>
        </MenuList>
      </MenuPopover>
    </Menu>
  );
}

function decoItems(kind: string, label: string): Item[] {
  return [
    { label: `${label} 추가`, icon: <I.AddRegular />, onClick: () => openDialog("deco", { kind }) },
    { label: "템플릿에서 추가", icon: <I.DocumentCopyRegular />, onClick: () => openDialog("deco-templates", { kind }) },
    { label: `${label} 편집`, icon: <I.EditRegular />, onClick: () => openDialog("deco-manage", { kind, mode: "edit" }) },
    { label: `${label} 제거`, icon: <I.DeleteRegular />, onClick: () => openDialog("deco-manage", { kind, mode: "remove" }) },
  ];
}

async function chooseImage() {
  const f = await pickFiles(IMAGE_FILTER, false);
  if (!f[0]) return;
  try {
    const [w, h] = await api.imageSize(f[0]);
    useApp.setState({ pendingImage: { path: f[0], w, h } });
    setTool("add-image");
    toast("이미지를 넣을 위치를 클릭하거나 드래그하세요");
  } catch (e) {
    toast(String(e), "error");
  }
}

function HomeTab() {
  const zoom = useApp((s) => (s.active != null ? s.docs[s.active]?.zoom : 100));
  const hasDoc = useApp((s) => s.active != null);
  return (
    <>
      <Group label="도구">
        <ToolBtn tool="select" icon={<I.CursorRegular />} label="선택" large title="텍스트 선택 / 주석 선택·이동" />
        <ToolBtn tool="hand" icon={<I.HandRightRegular />} label="손 도구" large title="문서 이동" />
      </Group>
      <Group label="축소/확대">
        <Col>
          <Btn icon={<I.ZoomInRegular />} label="확대" disabled={!hasDoc} onClick={() => zoomStep(1)} />
          <Btn icon={<I.ZoomOutRegular />} label="축소" disabled={!hasDoc} onClick={() => zoomStep(-1)} />
          <MenuBtn icon={<I.PageFitRegular />} label={`${Math.round(zoom ?? 100)}%`} items={[
            { label: "실제 크기", onClick: () => setZoom(100) },
            { label: "너비 맞추기", onClick: () => fit("width") },
            { label: "높이 맞추기", onClick: () => fit("height") },
            { label: "창 맞추기", onClick: () => fit("page") },
            { divider: true, label: "" },
            ...[50, 75, 100, 125, 150, 200, 300, 400].map((z) => ({ label: `${z}%`, onClick: () => setZoom(z) })),
          ]} />
        </Col>
      </Group>
      <Group label="주석">
        <ToolBtn tool="highlight" icon={<I.HighlightRegular />} label="강조" large />
        <MenuBtn icon={<I.ShapesRegular />} label="도형" large items={[
          { label: "사각형", icon: <I.SquareRegular />, onClick: () => setTool("square") },
          { label: "원", icon: <I.OvalRegular />, onClick: () => setTool("circle") },
          { label: "선", icon: <I.LineHorizontal1Regular />, onClick: () => setTool("line") },
          { label: "화살표", icon: <I.ArrowRightRegular />, onClick: () => setTool("arrow") },
          { label: "다각형", icon: <I.PentagonRegular />, onClick: () => setTool("polygon") },
          { label: "연결선", icon: <I.InkStrokeRegular />, onClick: () => setTool("polyline") },
        ]} />
        <ToolBtn tool="note" icon={<I.NoteRegular />} label="노트" large />
      </Group>
      <Group label="편집">
        <ToolBtn tool="add-text" icon={<I.TextAddRegular />} label={"텍스트\n추가"} large />
        <Btn icon={<I.ImageAddRegular />} label={"이미지\n추가"} large disabled={!hasDoc} onClick={chooseImage} />
        <ToolBtn tool="edit-text" icon={<I.TextEditStyleRegular />} label={"기존 텍스트\n수정"} large title="원래 PDF에 있던 글자를 한 줄씩 클릭해 고칩니다" />
      </Group>
      <Group label="도구">
        <ToolBtn tool="crop" icon={<I.CropRegular />} label="자르기" large title="자를 영역을 드래그하세요" />
        <Col>
          <Btn icon={<I.SearchRegular />} label="검색" disabled={!hasDoc} onClick={() => useApp.setState({ left: "search" })} />
          <ToolBtn tool="screenshot" icon={<I.ScreenshotRegular />} label="스크린샷" title="영역을 드래그하면 클립보드에 복사됩니다" />
          <Btn icon={<I.CopyRegular />} label="텍스트 복사" disabled={!hasDoc} onClick={copySelection} />
        </Col>
      </Group>
      <Group label="AI">
        <Btn icon={<I.SparkleRegular />} label={"AI\n요약"} large disabled={!hasDoc} onClick={() => askClaude("summarize")} />
        <Btn icon={<I.TranslateRegular />} label={"AI\n번역"} large disabled={!hasDoc} onClick={() => askClaude("translate")} />
      </Group>
      <ToolOptions />
    </>
  );
}

function EditTab() {
  const hasDoc = useApp((s) => s.active != null);
  return (
    <>
      <Group label="추가">
        <ToolBtn tool="add-text" icon={<I.TextAddRegular />} label={"텍스트\n추가"} large title="클릭하거나 영역을 드래그한 뒤 입력하세요" />
        <Btn icon={<I.ImageAddRegular />} label={"이미지\n추가"} large disabled={!hasDoc} onClick={chooseImage} />
        <ToolBtn tool="add-link" icon={<I.LinkRegular />} label={"링크\n추가"} large title="링크 영역을 드래그하세요" />
      </Group>
      <Group label="페이지 꾸미기">
        <MenuBtn icon={<I.WaterRegular />} label="워터마크" large items={decoItems("watermark", "워터마크")} />
        <MenuBtn icon={<I.ColorBackgroundRegular />} label="배경화면" large items={decoItems("background", "배경화면")} />
        <MenuBtn icon={<I.DocumentHeaderRegular />} label={"머리글 &\n바닥글"} large items={decoItems("header", "머리글 & 바닥글")} />
        <MenuBtn icon={<I.NumberSymbolRegular />} label={"페이지\n번호"} large items={decoItems("pagenum", "페이지 번호")} />
        <MenuBtn icon={<I.TextNumberListLtrRegular />} label={"베이츠\n번호"} large items={decoItems("bates", "베이츠 번호")} />
      </Group>
      <Group label="편집 스타일">
        <ToolBtn tool="edit-text" icon={<I.TextEditStyleRegular />} label={"기존 텍스트\n수정"} large title="원래 PDF에 있던 글자를 한 줄씩 클릭해 고칩니다" />
      </Group>
      <ToolOptions />
    </>
  );
}

function AnnotTab() {
  const showAnnots = useApp((s) => s.showAnnots);
  const hasDoc = useApp((s) => s.active != null);
  const tool = useApp((s) => s.tool);
  return (
    <>
      <Group label="강조">
        <ToolBtn tool="highlight" icon={<I.HighlightRegular />} label="강조" large title="강조할 텍스트를 드래그하세요" />
        <ToolBtn tool="area" icon={<I.SelectObjectRegular />} label={"영역\n강조"} large title="강조할 영역을 드래그하세요" />
        <MenuBtn icon={<I.TextUnderlineRegular />} label={"텍스트\n표시"} large on={["underline", "strikeout", "squiggly", "caret"].includes(tool)} items={[
          { label: "밑줄", icon: <I.TextUnderlineRegular />, onClick: () => setTool("underline") },
          { label: "취소선", icon: <I.TextStrikethroughRegular />, onClick: () => setTool("strikeout") },
          { label: "구불구불한 선", icon: <I.TextBaselineRegular />, onClick: () => setTool("squiggly") },
          { label: "삽입 기호", icon: <I.CaretUpRegular />, onClick: () => setTool("caret") },
        ]} />
      </Group>
      <Group label="그리기">
        <ToolBtn tool="ink" icon={<I.PenRegular />} label="연필" large />
        <ToolBtn tool="eraser" icon={<I.EraserRegular />} label="지우개" large title="연필로 그린 부분을 문질러 지웁니다" />
      </Group>
      <Group label="텍스트">
        <ToolBtn tool="typewriter" icon={<I.KeyboardRegular />} label="타자기" large title="경계선 없는 텍스트" />
        <ToolBtn tool="textbox" icon={<I.TextboxRegular />} label={"텍스트\n박스"} large />
        <ToolBtn tool="callout" icon={<I.ChatRegular />} label={"텍스트\n말풍선"} large title="가리킬 위치를 클릭하세요" />
      </Group>
      <Group label="도형">
        <MenuBtn icon={<I.ShapesRegular />} label="도형" large on={["square", "circle", "line", "arrow", "polygon", "polyline"].includes(tool)} items={[
          { label: "사각형", icon: <I.SquareRegular />, onClick: () => setTool("square") },
          { label: "원", icon: <I.OvalRegular />, onClick: () => setTool("circle") },
          { label: "선", icon: <I.LineHorizontal1Regular />, onClick: () => setTool("line") },
          { label: "화살표", icon: <I.ArrowRightRegular />, onClick: () => setTool("arrow") },
          { label: "다각형", icon: <I.PentagonRegular />, onClick: () => setTool("polygon") },
          { label: "연결선", icon: <I.InkStrokeRegular />, onClick: () => setTool("polyline") },
        ]} />
        <ToolBtn tool="note" icon={<I.NoteRegular />} label="노트" large />
        <MenuBtn icon={<I.RulerRegular />} label="측정" large on={["distance", "perimeter", "area_measure"].includes(tool)} items={[
          { label: "거리", onClick: () => setTool("distance") },
          { label: "둘레", onClick: () => setTool("perimeter") },
          { label: "영역", onClick: () => setTool("area_measure") },
          { divider: true, label: "" },
          { label: "측정 설정 (축척)", icon: <I.SettingsRegular />, onClick: () => openDialog("measure") },
        ]} />
      </Group>
      <Group label="스탬프 & 서명">
        <StampMenu />
        <SignatureMenu />
        <ToolBtn tool="file" icon={<I.AttachRegular />} label={"첨부\n파일"} large title="파일을 붙일 위치를 클릭하세요" />
      </Group>
      <Group label="관리">
        <Btn icon={<I.NoteAddRegular />} label={"메모\n생성"} large disabled={!hasDoc} onClick={() => openDialog("memo")} />
        <Btn icon={showAnnots ? <I.EyeRegular /> : <I.EyeOffRegular />} label={"주석\n표시"} large on={showAnnots} disabled={!hasDoc} onClick={() => useApp.setState({ showAnnots: !showAnnots })} />
        <Btn icon={<I.CommentMultipleRegular />} label={"주석\n목록"} large disabled={!hasDoc} onClick={() => useApp.setState({ left: "comments" })} />
      </Group>
      <ToolOptions />
    </>
  );
}

function ConvertTab() {
  const hasDoc = useApp((s) => s.active != null);
  return (
    <>
      <Group label="PDF에서 Office·한글로">
        <Btn icon={<I.DocumentRegular />} label={"Word로\n변환"} large disabled={!hasDoc} onClick={() => openDialog("convert", { format: "docx" })} title="PDF를 Word 문서(.docx)로 변환" />
        <Btn icon={<I.TableSimpleRegular />} label={"Excel로\n변환"} large disabled={!hasDoc} onClick={() => openDialog("convert", { format: "xlsx" })} title="PDF를 Excel 통합 문서(.xlsx)로 변환" />
        <Btn icon={<I.SlideTextRegular />} label={"PowerPoint\n로 변환"} large disabled={!hasDoc} onClick={() => openDialog("convert", { format: "pptx" })} title="PDF를 PowerPoint(.pptx)로 변환" />
        <Btn icon={<I.DocumentDataRegular />} label={"한글로\n변환"} large disabled={!hasDoc} onClick={() => openDialog("convert", { format: "hwpx" })} title="PDF를 한글 문서(.hwpx)로 변환" />
      </Group>
      <Group label="PDF에서 기타 형식으로">
        <Btn icon={<I.ImageMultipleRegular />} label={"이미지로\n변환"} large disabled={!hasDoc} onClick={() => openDialog("export-images")} />
        <Btn icon={<I.DocumentTextRegular />} label={"텍스트로\n변환"} large disabled={!hasDoc} onClick={() => openDialog("export-text")} />
      </Group>
      <Group label="PDF 만들기">
        <Btn icon={<I.DocumentPdfRegular />} label={"Office·한글\n→ PDF"} large onClick={() => openDialog("office-to-pdf")} title="Word·Excel·PowerPoint·한글 문서를 PDF로 변환 (설치된 프로그램 사용)" />
        <Btn icon={<I.ImageAddRegular />} label={"이미지에서\nPDF 생성"} large onClick={createFromImages} />
      </Group>
    </>
  );
}

function FormTab() {
  const hasDoc = useApp((s) => s.active != null);
  const showFields = useApp((s) => s.showFields);
  return (
    <>
      <Group label="양식 필드 만들기">
        <ToolBtn tool="form-text" icon={<I.TextboxRegular />} label={"텍스트\n필드"} large title="입력 칸을 넣을 영역을 드래그하세요 (클릭하면 기본 크기)" />
        <ToolBtn tool="form-check" icon={<I.CheckboxCheckedRegular />} label="체크박스" large title="체크박스를 넣을 위치를 클릭하거나 드래그하세요" />
      </Group>
      <Group label="양식 채우기">
        <Btn icon={<I.CursorRegular />} label={"채우기\n(선택 도구)"} large disabled={!hasDoc} onClick={() => setTool("select")} title="선택 도구로 입력 칸을 클릭하면 바로 입력할 수 있습니다" />
        <Btn icon={<I.HighlightRegular />} label={"필드\n강조"} large on={showFields} disabled={!hasDoc} onClick={() => useApp.setState({ showFields: !showFields })} title="입력할 수 있는 칸을 파란색으로 표시" />
      </Group>
      <Group label="안내">
        <div className="muted" style={{ maxWidth: 260, fontSize: 11.5, lineHeight: 1.5, marginTop: 4 }}>
          입력 칸은 선택 도구로 클릭해 채웁니다. 필드를 지우려면 필드 도구를 켠 상태에서 필드를 오른쪽 클릭하세요. 한글도 그대로 저장됩니다.
        </div>
      </Group>
    </>
  );
}

function ViewTab() {
  const d = useApp((s) => (s.active != null ? s.docs[s.active] : null));
  const grid = useApp((s) => s.grid);
  const rulers = useApp((s) => s.rulers);
  const tile = useApp((s) => s.tile);
  const orderLen = useApp((s) => s.order.length);
  const st = { grid, rulers, tile, order: orderLen };
  const hasDoc = !!d;
  const setMode = (mode: "single" | "continuous" | "two" | "two-continuous") => {
    if (!d) return;
    updateDoc(d.info.id, { mode });
    saveSettings({ ui: { ...useApp.getState().settings.ui, mode } });
  };
  const bgs = [
    { label: "기본 (연보라 회색)", c: "#ECE8F4" }, { label: "회색", c: "#E6E6E6" }, { label: "어두운 회색", c: "#5F5A66" }, { label: "흰색", c: "#FFFFFF" }, { label: "연두", c: "#E8F3E1" }, { label: "베이지", c: "#F4EFE3" },
  ];
  return (
    <>
      <Group label="축소 및 확대">
        <Btn icon={<I.ZoomInRegular />} label="확대" large disabled={!hasDoc} onClick={() => zoomStep(1)} />
        <Btn icon={<I.ZoomOutRegular />} label="축소" large disabled={!hasDoc} onClick={() => zoomStep(-1)} />
        <Col>
          <Btn icon={<I.DocumentOnePageRegular />} label="실제 크기" disabled={!hasDoc} onClick={() => setZoom(100)} />
          <Btn icon={<I.ArrowAutofitWidthRegular />} label="너비 맞추기" on={d?.fit === "width"} disabled={!hasDoc} onClick={() => fit("width")} />
          <Btn icon={<I.ArrowAutofitHeightRegular />} label="높이 맞추기" on={d?.fit === "height"} disabled={!hasDoc} onClick={() => fit("height")} />
        </Col>
        <Col>
          <Btn icon={<I.PageFitRegular />} label="창 맞추기" on={d?.fit === "page"} disabled={!hasDoc} onClick={() => fit("page")} />
          <ToolBtn tool="zoom-area" icon={<I.ZoomInRegular />} label="영역 확대" />
        </Col>
      </Group>
      <Group label="페이지 보기 방식">
        <Col>
          <Btn icon={<I.DocumentOnePageRegular />} label="단일 페이지" on={d?.mode === "single"} disabled={!hasDoc} onClick={() => setMode("single")} />
          <Btn icon={<I.DocumentPageBreakRegular />} label="단일 페이지 스크롤" on={d?.mode === "continuous"} disabled={!hasDoc} onClick={() => setMode("continuous")} />
          <Btn icon={<I.BookOpenRegular />} label="두 페이지" on={d?.mode === "two"} disabled={!hasDoc} onClick={() => setMode("two")} />
        </Col>
        <Col>
          <Btn icon={<I.DocumentOnePageColumnsRegular />} label="두 페이지 스크롤" on={d?.mode === "two-continuous"} disabled={!hasDoc} onClick={() => setMode("two-continuous")} />
          <Btn icon={<I.BookRegular />} label="별도 표지" on={d?.cover} disabled={!hasDoc} onClick={() => d && updateDoc(d.info.id, { cover: !d.cover })} />
          <MenuBtn icon={<I.PaintBucketRegular />} label="배경 색상" items={bgs.map((b) => ({ label: b.label, onClick: () => saveSettings({ ui: { ...useApp.getState().settings.ui, bg: b.c } }) }))} />
        </Col>
      </Group>
      <Group label="화면">
        <Btn icon={<I.BookOpenRegular />} label={"읽기\n모드"} large disabled={!hasDoc} onClick={() => readingMode(true)} />
        <Btn icon={<I.FullScreenMaximizeRegular />} label={"전체\n화면"} large onClick={() => toggleFullscreen()} />
      </Group>
      <Group label="회전시켜서 보기">
        <Col>
          <Btn icon={<I.ArrowRotateClockwiseRegular />} label="시계 방향" disabled={!hasDoc} onClick={() => rotateView(90)} />
          <Btn icon={<I.ArrowRotateCounterclockwiseRegular />} label="시계 반대 방향" disabled={!hasDoc} onClick={() => rotateView(-90)} />
        </Col>
      </Group>
      <Group label="북마크">
        <Btn icon={<I.BookmarkAddRegular />} label={"자동\n북마크"} large disabled={!hasDoc} onClick={() => openDialog("auto-bookmark")} />
      </Group>
      <Group label="눈금자와 격자">
        <Col>
          <Btn icon={<I.RulerRegular />} label="눈금자" on={st.rulers} onClick={() => useApp.setState({ rulers: !st.rulers })} />
          <Btn icon={<I.GridRegular />} label="격자" on={st.grid} onClick={() => useApp.setState({ grid: !st.grid })} />
          <Btn icon={<I.DismissRegular />} label="안내선 지우기" onClick={() => useApp.setState({ guides: { v: [], h: [] } })} title="눈금자를 더블 클릭하면 안내선이 추가됩니다" />
        </Col>
      </Group>
      <Group label="타일">
        <Col>
          <Btn icon={<I.SplitVerticalRegular />} label="수직 타일" on={st.tile === "vertical"} disabled={st.order < 2} onClick={() => useApp.setState({ tile: st.tile === "vertical" ? "none" : "vertical" })} title="문서 두 개를 좌우로 나란히 봅니다" />
          <Btn icon={<I.SplitHorizontalRegular />} label="수평 타일" on={st.tile === "horizontal"} disabled={st.order < 2} onClick={() => useApp.setState({ tile: st.tile === "horizontal" ? "none" : "horizontal" })} title="문서 두 개를 위아래로 봅니다" />
          <Btn icon={<I.DocumentRegular />} label="타일 해제" disabled={st.tile === "none"} onClick={() => useApp.setState({ tile: "none" })} />
        </Col>
      </Group>
    </>
  );
}

function OrganizeTab() {
  const organizer = useApp((s) => s.organizer);
  const thumb = useApp((s) => s.settings.ui.thumbSize);
  const hasDoc = useApp((s) => s.active != null);
  const setThumb = (v: number) => saveSettings({ ui: { ...useApp.getState().settings.ui, thumbSize: Math.max(80, Math.min(400, v)) } });
  return (
    <>
      <Group label="페이지 구성">
        <Btn icon={<I.Grid28Regular />} label={"페이지\n구성 화면"} large on={organizer} disabled={!hasDoc} onClick={() => useApp.setState({ organizer: !organizer })} />
        <Col>
          <Btn icon={<I.ZoomInRegular />} label="페이지 확대" disabled={!hasDoc} onClick={() => { useApp.setState({ organizer: true }); setThumb(thumb + 40); }} />
          <Btn icon={<I.ZoomOutRegular />} label="페이지 축소" disabled={!hasDoc} onClick={() => { useApp.setState({ organizer: true }); setThumb(thumb - 40); }} />
        </Col>
      </Group>
      <Group label="페이지">
        <Btn icon={<I.ArrowRotateCounterclockwiseRegular />} label={"왼쪽\n회전"} large disabled={!hasDoc} onClick={() => rotateSelected(-90)} />
        <Btn icon={<I.ArrowRotateClockwiseRegular />} label={"오른쪽\n회전"} large disabled={!hasDoc} onClick={() => rotateSelected(90)} />
        <Btn icon={<I.DeleteRegular />} label="삭제" large disabled={!hasDoc} onClick={deleteSelectedPages} />
      </Group>
      <Group label="문서">
        <Btn icon={<I.DocumentArrowRightRegular />} label="추출" large disabled={!hasDoc} onClick={() => openDialog("extract")} />
        <MenuBtn icon={<I.SplitVerticalRegular />} label="분할" large items={[
          { label: "PDF 분할", onClick: () => openDialog("split") },
          { label: "페이지 분할", onClick: () => openDialog("page-split") },
        ]} />
        <MenuBtn icon={<I.DocumentAddRegular />} label="삽입" large items={[
          { label: "빈 페이지", onClick: () => openDialog("insert", { mode: "blank" }) },
          { label: "PDF에서", onClick: () => openDialog("insert", { mode: "pdf" }) },
          { label: "이미지에서", onClick: () => openDialog("insert", { mode: "image" }) },
        ]} />
      </Group>
      <Group label="페이지 설정">
        <Btn icon={<I.CropRegular />} label="자르기" large disabled={!hasDoc} onClick={() => openDialog("crop")} />
        <Btn icon={<I.ArrowRotateClockwiseRegular />} label="회전" large disabled={!hasDoc} onClick={() => openDialog("rotate")} />
        <Btn icon={<I.ResizeRegular />} label="크기" large disabled={!hasDoc} onClick={() => openDialog("resize")} />
        <MenuBtn icon={<I.AppsListRegular />} label="더보기" large items={[
          { label: "바꾸기", onClick: () => openDialog("replace") },
          { label: "페이지 레이블", onClick: () => openDialog("labels") },
          { label: "페이지 박스", onClick: () => openDialog("boxes") },
        ]} />
      </Group>
    </>
  );
}

function ToolsTab() {
  const hasDoc = useApp((s) => s.active != null);
  const secured = useApp((s) => (s.active != null ? s.docs[s.active]?.info.secured : false));
  return (
    <>
      <Group label="문서 도구">
        <Btn icon={<I.MergeRegular />} label={"PDF\n병합"} large onClick={() => openDialog("merge")} />
        <Btn icon={<I.FolderZipRegular />} label={"PDF\n압축"} large onClick={() => openDialog("compress")} />
        <Btn icon={<I.DocumentQueueRegular />} label={"일괄\n편집"} large onClick={() => openDialog("batch")} title="여러 PDF에 워터마크·암호·회전·압축 등을 한 번에 적용" />
      </Group>
      <Group label="인식·비교">
        <Btn icon={<I.ScanTextRegular />} label="OCR" large disabled={!hasDoc} onClick={() => openDialog("ocr")} title="스캔한 페이지의 글자를 인식해 검색·복사할 수 있게 만듭니다" />
        <Btn icon={<I.SplitVerticalRegular />} label={"PDF\n비교"} large disabled={!hasDoc} onClick={() => openDialog("compare")} title="두 PDF의 달라진 글자를 찾아 표시" />
      </Group>
      <Group label="보안">
        <Btn icon={<I.LockClosedRegular />} label={"암호\n설정"} large on={!!secured} disabled={!hasDoc} onClick={() => openDialog("security")} title="열기 암호와 인쇄·복사·편집 권한을 설정 (AES-256)" />
        <Btn icon={<I.LockOpenRegular />} label={"보안\n해제"} large disabled={!hasDoc || !secured} onClick={async () => {
          const d = activeDoc();
          if (!d) return;
          const info = await api.setSecurity(d.info.id, null).catch((e) => { toast(String(e), "error"); return null; });
          if (info) { const { applyInfo } = await import("../store"); applyInfo(info); toast("보안을 해제했습니다. 저장하면 암호 없이 저장됩니다.", "success"); }
        }} title="이 문서에 설정한 암호를 지웁니다 (저장할 때 반영)" />
      </Group>
      <Group label="문서">
        <ToolBtn tool="screenshot" icon={<I.ScreenshotRegular />} label="스크린샷" large title="영역을 드래그하면 클립보드에 복사됩니다" />
        <Btn icon={<I.InfoRegular />} label={"파일\n속성"} large disabled={!hasDoc} onClick={() => openDialog("properties")} />
        <Btn icon={<I.PrintRegular />} label="인쇄" large disabled={!hasDoc} onClick={() => openDialog("print")} />
      </Group>
    </>
  );
}

function AiTab() {
  const hasDoc = useApp((s) => s.active != null);
  const provider = useApp((s) => s.settings.ai.provider);
  const setProvider = (p: AiProvider) => {
    saveSettings({ ai: { ...useApp.getState().settings.ai, provider: p } });
    if (useApp.getState().aiView) api.aiViewNewChat(p).catch(() => {});
  };
  return (
    <>
      <Group label="AI">
        <Btn icon={<I.SparkleRegular />} label={"AI\n요약"} large disabled={!hasDoc} onClick={() => askClaude("summarize")} />
        <Btn icon={<I.TranslateRegular />} label={"AI\n번역"} large disabled={!hasDoc} onClick={() => askClaude("translate")} />
        <Btn icon={<I.PanelLeftRegular />} label={"AI 패널\n열기"} large onClick={() => useApp.setState({ right: "ai" })} />
      </Group>
      <Group label="사용할 AI">
        <div style={{ display: "flex", flexDirection: "column", gap: 4, marginTop: 4 }}>
          <Dropdown size="small" style={{ minWidth: 150 }} value={AI_PROVIDERS.find((p) => p.id === provider)?.name} selectedOptions={[provider]} onOptionSelect={(_, d) => setProvider(d.optionValue as AiProvider)}>
            {AI_PROVIDERS.map((p) => <Option key={p.id} value={p.id}>{p.name}</Option>)}
          </Dropdown>
          <span className="muted" style={{ fontSize: 11 }}>각 서비스 계정으로 로그인해서 사용 (추가 비용 없음)</span>
        </div>
      </Group>
    </>
  );
}

const TABS: { id: string; label: string; cls?: string }[] = [
  { id: "home", label: "홈" },
  { id: "edit", label: "편집" },
  { id: "annot", label: "주석" },
  { id: "convert", label: "변환" },
  { id: "form", label: "양식" },
  { id: "view", label: "보기" },
  { id: "organize", label: "구성" },
  { id: "tools", label: "도구" },
  { id: "ai", label: "AI", cls: "ai" },
];

export default function Ribbon() {
  const tab = useApp((s) => s.ribbonTab);
  return (
    <>
      <div className="rtabs">
        <button className="rtab file" onClick={() => useApp.setState({ backstage: true })}>파일</button>
        {TABS.map((t) => (
          <button key={t.id} className={`rtab ${t.cls ?? ""} ${tab === t.id ? "active" : ""}`} onClick={() => useApp.setState({ ribbonTab: t.id, organizer: t.id === "organize" ? useApp.getState().organizer : false })}>
            {t.label}
          </button>
        ))}
        <div className="spacer" />
      </div>
      <div className="ribbon">
        {tab === "home" && <HomeTab />}
        {tab === "edit" && <EditTab />}
        {tab === "annot" && <AnnotTab />}
        {tab === "convert" && <ConvertTab />}
        {tab === "form" && <FormTab />}
        {tab === "view" && <ViewTab />}
        {tab === "organize" && <OrganizeTab />}
        {tab === "tools" && <ToolsTab />}
        {tab === "ai" && <AiTab />}
      </div>
    </>
  );
}

export { selectedPagesOrCurrent, edit, activeDoc };
