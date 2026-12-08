/** A plain note needs its text; an error has a title and may add a detail under it. */
export type ViewNoteProps =
  | { kind: "note"; /** The text of the note. */ message: string; title?: undefined }
  | { kind: "error"; /** The error's title. */ title: string; /** The detail under the title. */ message?: string };

/** A centred note for a view that has nothing to draw: a plain note (a polite status) or an error (an alert). */
export function ViewNote({ kind, message, title }: ViewNoteProps) {
  if (kind === "error") {
    return (
      <div className="gu-state-note gu-state-note-error" role="alert">
        <p className="gu-state-note-title">{title}</p>
        {message ? <p className="gu-state-note-text">{message}</p> : null}
      </div>
    );
  }
  return (
    <div className="gu-state-note" role="status">
      <p className="gu-state-note-text">{message}</p>
    </div>
  );
}
