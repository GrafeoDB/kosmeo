import { Tooltip } from "../page/Tooltip.js";

export interface ZoomControlsProps {
  onZoomIn(): void;
  onZoomOut(): void;
  onFit(): void;
}

function Icon({ d }: { d: string }) {
  return (
    <svg viewBox="0 0 16 16" width="15" height="15" aria-hidden="true" focusable="false">
      <path d={d} />
    </svg>
  );
}

/** Floating zoom in, zoom out and fit buttons, bottom-right in the nearest positioned container. */
export function ZoomControls({ onZoomIn, onZoomOut, onFit }: ZoomControlsProps) {
  return (
    <div className="gu-float gu-zoom" role="group" aria-label="Zoom">
      <Tooltip content="Zoom in" side="left" type="label">
        <button type="button" aria-label="Zoom in" onClick={onZoomIn}>
          <Icon d="M8 3.5v9M3.5 8h9" />
        </button>
      </Tooltip>
      <Tooltip content="Zoom out" side="left" type="label">
        <button type="button" aria-label="Zoom out" onClick={onZoomOut}>
          <Icon d="M3.5 8h9" />
        </button>
      </Tooltip>
      <Tooltip content="Fit to view" side="left" type="label">
        <button type="button" aria-label="Fit to view" onClick={onFit}>
          <Icon d="M3 6V3h3M10 3h3v3M13 10v3h-3M6 13H3v-3" />
        </button>
      </Tooltip>
    </div>
  );
}
