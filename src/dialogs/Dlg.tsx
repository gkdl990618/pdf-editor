import React, { useState } from "react";
import { Dialog, DialogSurface, DialogBody, DialogTitle, DialogContent, DialogActions, Button, Spinner } from "@fluentui/react-components";
import { closeDialog } from "../store";

export function Dlg({ title, children, onOk, okLabel = "적용", width = 480, cancelLabel = "취소", okDisabled, extraActions, hideOk }: {
  title: string; children: React.ReactNode; onOk?: () => Promise<boolean | void> | boolean | void; okLabel?: string; width?: number; cancelLabel?: string; okDisabled?: boolean; extraActions?: React.ReactNode; hideOk?: boolean;
}) {
  const [busy, setBusy] = useState(false);
  const ok = async () => {
    if (!onOk) return closeDialog();
    setBusy(true);
    try {
      const r = await onOk();
      if (r !== false) closeDialog();
    } finally {
      setBusy(false);
    }
  };
  return (
    <Dialog open onOpenChange={(_, d) => { if (!d.open && !busy) closeDialog(); }}>
      <DialogSurface style={{ maxWidth: width, width: "92vw" }} onKeyDown={(e) => e.stopPropagation()}>
        <DialogBody>
          <DialogTitle>{title}</DialogTitle>
          <DialogContent style={{ maxHeight: "70vh", overflow: "auto", paddingTop: 6 }}>{children}</DialogContent>
          <DialogActions style={{ alignItems: "center" }}>
            {extraActions}
            {busy && <Spinner size="tiny" />}
            {!hideOk && <Button appearance="primary" onClick={ok} disabled={busy || okDisabled}>{okLabel}</Button>}
            <Button onClick={() => !busy && closeDialog()}>{hideOk ? "닫기" : cancelLabel}</Button>
          </DialogActions>
        </DialogBody>
      </DialogSurface>
    </Dialog>
  );
}
