//! The app's stylesheet, injected once at the document root.

pub const STYLESHEET: &str = r"
* { box-sizing: border-box; }
body { margin: 0; background: #f3f4f6; }
.app {
  font-family: -apple-system, Roboto, system-ui, sans-serif;
  max-width: 480px; margin: 0 auto; min-height: 100vh;
  display: flex; flex-direction: column; color: #14181f; background: #f3f4f6;
}
.topbar {
  position: sticky; top: 0; z-index: 5;
  padding: calc(16px + env(safe-area-inset-top, 0px)) 16px 12px; background: #f3f4f6;
}
.topbar h1 { margin: 0; font-size: 24px; }
.topbar .subtitle { margin: 2px 0 0; color: #6b7280; font-size: 13px; }
.content { flex: 1; padding: 4px 16px 96px; }
.stack { display: flex; flex-direction: column; gap: 14px; }

.card { background: #fff; border: 1px solid #e5e7eb; border-radius: 14px; padding: 16px;
  display: flex; flex-direction: column; gap: 12px; }
.card-head { display: flex; align-items: center; justify-content: space-between; }
.card-head h2 { margin: 0; font-size: 15px; font-weight: 650; }

h2 { color: #111827; }
.muted { color: #6b7280; }
.small { font-size: 13px; }
.strong { font-weight: 600; }
.row { display: flex; gap: 10px; align-items: center; }
.row.between { justify-content: space-between; width: 100%; }

.btn { padding: 11px 16px; font-size: 15px; border-radius: 10px; border: 1px solid #d1d5db;
  background: #fff; color: #111827; cursor: pointer; }
.btn.block { width: 100%; }
.btn.large { padding: 15px; font-size: 17px; font-weight: 650; }
.btn.primary { background: #111827; color: #fff; border-color: #111827; }
.btn.primary:disabled { background: #9ca3af; border-color: #9ca3af; }
.btn.ghost { background: #f3f4f6; }
.btn.small { padding: 7px 12px; font-size: 13px; }
.btn:disabled { cursor: not-allowed; opacity: 0.7; }

.banner { display: flex; align-items: center; gap: 10px; padding: 12px 14px;
  border-radius: 12px; background: #fff; border: 1px solid #e5e7eb; font-size: 14px;
  width: 100%; text-align: left; color: #14181f; }
.banner.ok { background: #ecfdf5; border-color: #a7f3d0; }
.banner.tappable { cursor: pointer; }
.dot { width: 9px; height: 9px; border-radius: 50%; background: #9ca3af; flex: none; }
.dot.ok { background: #10b981; }

.preview { border: 1px solid #e5e7eb; border-radius: 10px; padding: 12px; background: #fafafa;
  display: flex; justify-content: center; }
.preview img { image-rendering: pixelated; width: 100%; max-width: 320px; }
.preview.empty { color: #9ca3af; font-size: 14px; padding: 34px; }

.stepper { display: flex; align-items: center; justify-content: center; gap: 20px; }
.step { width: 44px; height: 44px; border-radius: 10px; border: 1px solid #d1d5db;
  background: #f3f4f6; cursor: pointer;
  display: flex; align-items: center; justify-content: center; }
.step:disabled { opacity: 0.5; cursor: not-allowed; }
.step-value { font-size: 20px; font-weight: 650; min-width: 32px; text-align: center; }
.slider { flex: 1; }

.list-item { display: flex; align-items: center; justify-content: space-between; width: 100%;
  padding: 13px 14px; border: 1px solid #e5e7eb; border-radius: 10px; background: #fff;
  cursor: pointer; text-align: left; }
.list-item.selected { border-color: #10b981; background: #ecfdf5; }
.pill { font-size: 12px; font-weight: 600; color: #047857; background: #d1fae5;
  padding: 3px 9px; border-radius: 999px; }
.pill.ghost { color: #374151; background: #e5e7eb; }
.row-chevron { display: flex; color: #c3c8d0; }

.diagnostics { display: flex; flex-direction: column; gap: 10px; padding-top: 4px; }
.battery { display: flex; flex-direction: column; gap: 6px; }
.gauge { height: 8px; border-radius: 999px; background: #e5e7eb; overflow: hidden; }
.gauge-fill { height: 100%; background: #10b981; }

/* Device page. The hero is the one dark surface in the app — a printer is a physical thing,
   so its page opens on something with weight rather than another white card. */
.device-hero { position: relative; overflow: hidden; border-radius: 18px; padding: 18px;
  display: flex; flex-direction: column; gap: 18px; color: #f9fafb;
  background: radial-gradient(130% 150% at 0% 0%, #273244 0%, #151b26 55%, #0b0f16 100%); }
.device-hero::after { content: ''; position: absolute; right: -56px; top: -72px;
  width: 200px; height: 200px; border-radius: 50%; pointer-events: none;
  background: radial-gradient(circle, rgba(148,163,184,0.20), transparent 70%); }
.device-hero.live::after { background: radial-gradient(circle, rgba(16,185,129,0.34), transparent 70%); }
.device-hero-top { display: flex; align-items: center; justify-content: space-between;
  position: relative; z-index: 1; }
.device-glyph { display: flex; align-items: center; justify-content: center;
  width: 44px; height: 44px; border-radius: 13px; color: #e5e7eb;
  background: rgba(255,255,255,0.07); border: 1px solid rgba(255,255,255,0.10); }
.device-status { display: inline-flex; align-items: center; gap: 7px; padding: 5px 12px 5px 9px;
  border-radius: 999px; font-size: 12px; font-weight: 650; color: #e5e7eb;
  background: rgba(255,255,255,0.07); border: 1px solid rgba(255,255,255,0.10); }
.device-status .dot.ok { box-shadow: 0 0 0 3px rgba(16,185,129,0.22); }
.device-hero-name { position: relative; z-index: 1; font-size: 23px; font-weight: 700;
  letter-spacing: -0.02em; line-height: 1.15; }
.device-hero-model { position: relative; z-index: 1; margin-top: 4px; font-size: 12px;
  font-weight: 650; letter-spacing: 0.01em; color: #cbd5e1; }
.device-hero-mac { position: relative; z-index: 1; margin-top: 3px; font-size: 12px;
  font-family: ui-monospace, SFMono-Regular, Menlo, monospace; letter-spacing: 0.09em;
  color: #94a3b8; }

.device-empty { display: flex; align-items: center; gap: 10px; padding: 22px 16px;
  border-radius: 14px; background: #fff; border: 1px dashed #d1d5db; font-size: 14px; }

.vitals { display: flex; align-items: stretch; gap: 14px; padding: 16px; border-radius: 16px;
  background: #fff; border: 1px solid #e5e7eb; }
/* A printer with no battery drops the charge dial; its readiness tile takes the full row. */
.vitals.no-battery { padding: 14px 16px; }
.ring { position: relative; flex: none; width: 96px; height: 96px; }
.ring-track { stroke: #eceef1; }
.ring-value { transition: stroke-dasharray 0.5s ease; }
.ring-face { position: absolute; inset: 0; display: flex; flex-direction: column;
  align-items: center; justify-content: center; }
.ring-pct { font-size: 25px; font-weight: 700; letter-spacing: -0.03em; line-height: 1; }
.ring-unit { font-size: 13px; font-weight: 650; margin-left: 1px; color: #6b7280; }
.ring-cap { display: flex; align-items: center; gap: 3px; margin-top: 4px; font-size: 10px;
  font-weight: 650; text-transform: uppercase; letter-spacing: 0.07em; color: #6b7280; }
.ring-bolt { display: flex; color: #10b981; }

.vitals-side { flex: 1; min-width: 0; display: flex; flex-direction: column;
  justify-content: center; gap: 10px; }
.state-tile { padding: 9px 12px; border-radius: 12px; border: 1px solid; }
.state-tile.ready { background: #ecfdf5; border-color: #a7f3d0; color: #065f46; }
.state-tile.busy { background: #eff6ff; border-color: #bfdbfe; color: #1e40af; }
.state-tile.warn { background: #fff7ed; border-color: #fed7aa; color: #9a3412; }
.state-tile.muted { background: #f6f7f9; border-color: #e5e7eb; color: #6b7280; }
.state-name { font-size: 15px; font-weight: 650; }
.state-caption { font-size: 11px; font-weight: 600; opacity: 0.75; }

.stock { display: flex; align-items: center; gap: 11px; padding-left: 2px; }
.stock-swatch { flex: none; width: 66px; height: 46px; display: flex; align-items: center;
  justify-content: center; border-radius: 10px; background: #f6f7f9;
  border: 1px solid #eceef1; }
.stock-swatch.empty { background: repeating-linear-gradient(-45deg, #f6f7f9 0 6px, #eceef1 6px 12px); }
.stock-die { border: 1.5px dashed #94a3b8; border-radius: 3px; background: #fff; }
.stock-text { min-width: 0; }
.stock-size { font-size: 14px; font-weight: 650; }
.stock-paper { font-size: 12px; color: #6b7280; }

.device-actions { display: flex; gap: 10px; }
.device-actions .btn { flex: 1; white-space: nowrap; }
.btn-icon { display: inline-flex; vertical-align: -3px; margin-right: 7px; }

.spinner { width: 16px; height: 16px; border-radius: 50%; border: 2px solid #d1d5db;
  border-top-color: #111827; animation: spin 0.8s linear infinite; flex: none; }
@keyframes spin { to { transform: rotate(360deg); } }

.tabbar { position: fixed; bottom: 0; left: 0; right: 0; margin: 0 auto; max-width: 480px;
  height: calc(64px + env(safe-area-inset-bottom, 0px)); padding-bottom: env(safe-area-inset-bottom, 0px);
  display: flex; background: #ffffff; border-top: 1px solid #e5e7eb; z-index: 10; }
.tab { flex: 1; display: flex; flex-direction: column; align-items: center; justify-content: center;
  gap: 3px; background: none; border: none; cursor: pointer; color: #9ca3af; }
.tab.active { color: #111827; }
.tab-icon { display: flex; }
.tab-label { font-size: 11px; font-weight: 600; }

.toast { position: fixed; bottom: 78px; left: 50%; transform: translateX(-50%);
  max-width: 440px; width: calc(100% - 32px); padding: 12px 16px; border-radius: 12px;
  font-size: 14px; z-index: 20; box-shadow: 0 6px 20px rgba(0,0,0,0.15); }
.toast.info { background: #111827; color: #fff; }
.toast.success { background: #065f46; color: #fff; }
.toast.error { background: #991b1b; color: #fff; }

/* Editor workspace: the whole view is an interactive gray canvas that reports drag/pinch
   coordinates; the label sits inside it as a demarcated artboard. The SVG overlay fills the
   workspace and takes no pointer events. */
.editor-canvas-wrap { position: relative; flex: 1; min-height: 0; overflow: hidden;
  background: #e5e7eb; touch-action: none; user-select: none; }
.workspace { position: absolute; inset: 0; width: 100%; height: 100%; pointer-events: none; }

.editor { position: fixed; inset: 0; max-width: 480px; margin: 0 auto; display: flex; flex-direction: column;
  background: #f3f4f6; color: #14181f;
  font-family: -apple-system, Roboto, system-ui, sans-serif; }
.editor-topbar { display: flex; align-items: center; justify-content: space-between;
  padding: calc(12px + env(safe-area-inset-top, 0px)) 16px 12px;
  background: #fff; border-bottom: 1px solid #e5e7eb; }
.editor-title { flex: 1; text-align: center; font-size: 17px; font-weight: 650;
  overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.editor-name { flex: 1; min-width: 0; margin: 0 8px; padding: 8px 10px; font-size: 15px;
  border: 1px solid #e5e7eb; border-radius: 8px; background: #f9fafb; }
.print-body { flex: 1; overflow-y: auto; padding: 16px;
  padding-bottom: calc(16px + env(safe-area-inset-bottom, 0px)); }
.board { background: #fff; border-top: 1px solid #e5e7eb; }
.tool-panel { padding: 14px 16px; min-height: 128px; max-height: 40vh; overflow-y: auto;
  display: flex; flex-direction: column; gap: 12px; }
.tool-row { display: flex; gap: 8px; }
.layer-list { display: flex; flex-direction: column; gap: 6px; }
.tool-tabs { display: flex; border-top: 1px solid #e5e7eb; padding-bottom: env(safe-area-inset-bottom, 0px); }
.ttab { flex: 1; display: flex; flex-direction: column; align-items: center; gap: 3px; padding: 9px 0;
  background: none; border: none; color: #9ca3af; cursor: pointer; }
.ttab.active { color: #111827; }
.ttab-icon { display: flex; }
.ttab-label { font-size: 11px; font-weight: 600; }

.text-input { flex: 1; min-width: 0; padding: 10px; font-size: 15px; border: 1px solid #d1d5db; border-radius: 8px; }
.control { display: flex; flex-direction: column; gap: 8px; padding-top: 6px; border-top: 1px solid #f3f4f6; }
.seg { display: flex; gap: 6px; }
.seg .btn { flex: 1; }
.nudge { display: flex; flex-direction: column; align-items: center; gap: 6px; }
.template-grid { display: grid; grid-template-columns: 1fr 1fr; gap: 12px; }
.template-card { background: #fff; border: 1px solid #e5e7eb; border-radius: 14px; padding: 10px;
  display: flex; flex-direction: column; gap: 8px;
  width: 100%; font: inherit; color: inherit; cursor: pointer; -webkit-tap-highlight-color: transparent; }
.template-card:active { background: #f9fafb; }
.media-split { display: flex; flex: 1; min-height: 0; }
.media-filters { flex: 0 0 33%; display: flex; flex-direction: column; gap: 14px;
  padding: 16px; border-right: 1px solid #e5e7eb; overflow-y: auto; }
.filter-group { display: flex; flex-direction: column; gap: 6px; }
.filter-label { font-size: 12px; font-weight: 650; color: #6b7280; text-transform: uppercase;
  letter-spacing: 0.03em; }
.media-previews { flex: 1; overflow-y: auto; padding: 16px; }
.medium-list { display: flex; flex-direction: column; gap: 8px; }
.medium-row { display: flex; align-items: center; gap: 12px; width: 100%;
  padding: 8px 10px; background: #fff; border: 1px solid #e5e7eb; border-radius: 12px;
  font: inherit; color: inherit; text-align: left; cursor: pointer;
  -webkit-tap-highlight-color: transparent; }
.medium-row:active { background: #f9fafb; }
.medium-row-swatch { flex: 0 0 auto; width: 56px; height: 40px;
  display: flex; align-items: center; justify-content: center; }
.medium-row-swatch img { max-width: 100%; max-height: 100%; }
.medium-row-info { flex: 1; min-width: 0; }
.medium-delete-row { flex: 0 0 auto; width: 28px; height: 28px; display: flex;
  align-items: center; justify-content: center; padding: 0; line-height: 1; border: none;
  border-radius: 50%; background: transparent; color: #9ca3af; font-size: 20px; cursor: pointer;
  -webkit-tap-highlight-color: transparent; }
.medium-delete-row:active { background: #f3f4f6; color: #ef4444; }
.add-medium-row { display: flex; align-items: center; gap: 10px; width: 100%;
  padding: 10px; background: #fff; border: 1px dashed #cbd5e1; border-radius: 12px;
  font: inherit; color: #2563eb; cursor: pointer; -webkit-tap-highlight-color: transparent; }
.add-medium-row:active { background: #f9fafb; }
.add-medium-icon { display: flex; align-items: center; justify-content: center; }
.linklike { background: none; border: none; padding: 0; font: inherit; color: inherit;
  cursor: pointer; text-decoration: underline dotted; text-underline-offset: 2px;
  -webkit-tap-highlight-color: transparent; }
.template-thumb { border: 1px solid #e5e7eb; border-radius: 8px; overflow: hidden; background: #fff;
  aspect-ratio: 284 / 96; display: flex; align-items: center; justify-content: center; }
.template-thumb img { width: 100%; height: 100%; object-fit: contain; }
.template-name { font-size: 13px; text-align: center;
  overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
";
