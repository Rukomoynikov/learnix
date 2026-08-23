import { EditorView, basicSetup } from "codemirror";
import { nix } from "@replit/codemirror-lang-nix";

const learnNixTheme = EditorView.theme(
  {
    "&": {
      color: "#e6e6e6",
      backgroundColor: "#0b0d12",
      fontSize: "0.95rem",
    },
    ".cm-content": {
      caretColor: "#7ebab5",
      padding: "0.8rem 0",
    },
    ".cm-cursor, .cm-dropCursor": { borderLeftColor: "#7ebab5" },
    ".cm-gutters": {
      backgroundColor: "#0b0d12",
      color: "#6f7885",
      border: "none",
    },
    ".cm-activeLine, .cm-activeLineGutter": { backgroundColor: "#171a21" },
    "&.cm-focused .cm-selectionBackground, ::selection": {
      backgroundColor: "#29426d !important",
    },
  },
  { dark: true },
);

const editors = initializeEditors();
initializePageActions(editors);
localizeTimes(document);

function initializeEditors() {
  const editors = new Map();
  document.querySelectorAll("[data-editor-form]").forEach((form) => {
    if (!(form instanceof HTMLFormElement)) return;
    const id = form.dataset.editorId;
    const textarea = form.querySelector("[data-editor-source]");
    const host = form.querySelector("[data-editor-host]");
    if (!id || !(textarea instanceof HTMLTextAreaElement) || !host) return;
    editors.set(id, initializeEditor(form, textarea, host));
  });
  return editors;
}

function initializeEditor(form, textarea, host) {
  let persistedSource = textarea.value;
  const view = new EditorView({
    doc: textarea.value,
    parent: host,
    extensions: [
      basicSetup,
      nix(),
      learnNixTheme,
      EditorView.updateListener.of((update) => {
        if (update.docChanged) textarea.value = update.state.doc.toString();
      }),
    ],
  });
  textarea.classList.add("editor-fallback-hidden");

  const currentSource = () => view.state.doc.toString();
  const replaceSource = (source) => {
    if (source === currentSource()) return;
    view.dispatch({
      changes: { from: 0, to: view.state.doc.length, insert: source },
      selection: { anchor: 0 },
      scrollIntoView: true,
    });
    view.focus();
  };
  const canReplace = (next, action) => {
    const current = currentSource();
    if (current === next) return false;
    return (
      current === persistedSource ||
      window.confirm(`${action} This will replace your unsaved editor changes.`)
    );
  };

  document.addEventListener("htmx:afterRequest", (event) => {
    if (event.detail.elt === form && event.detail.successful) {
      persistedSource = currentSource();
    }
  });

  return {
    reset() {
      const starter = form.querySelector("[data-editor-starter]");
      if (!(starter instanceof HTMLTextAreaElement)) return;
      const question =
        form.dataset.editorId === "challenge"
          ? "Reset to the starter solution?"
          : "Reset to the original example?";
      if (canReplace(starter.value, question)) {
        replaceSource(starter.value);
      }
    },
    restore(source) {
      if (canReplace(source, "Restore this attempt?")) replaceSource(source);
    },
    jumpTo(lineNumber, columnNumber) {
      const line = view.state.doc.line(
        Math.max(1, Math.min(lineNumber, view.state.doc.lines)),
      );
      const column = Math.max(1, columnNumber || 1);
      const anchor = Math.min(line.from + column - 1, line.to);
      view.dispatch({
        selection: { anchor },
        effects: EditorView.scrollIntoView(anchor, { y: "center" }),
      });
      view.focus();
    },
  };
}

function initializePageActions(editors) {
  document.addEventListener("click", (event) => {
    const target = event.target;
    if (!(target instanceof Element)) return;

    const reset = target.closest("[data-reset-editor]");
    if (reset) {
      const editorId = reset.dataset.editorTarget || reset.closest("form")?.dataset.editorId;
      editors.get(editorId)?.reset();
      return;
    }

    const restore = target.closest("[data-restore-attempt]");
    if (restore) {
      const attempt = restore.closest(".attempt");
      const source = attempt?.querySelector(".attempt-source");
      if (source instanceof HTMLTextAreaElement) editors.get("challenge")?.restore(source.value);
      return;
    }

    const location = target.closest("[data-editor-line]");
    if (location) {
      const line = Number.parseInt(location.dataset.editorLine || "1", 10);
      const column = Number.parseInt(location.dataset.editorColumn || "1", 10);
      const editorId = location.dataset.editorTarget || "challenge";
      editors.get(editorId)?.jumpTo(line, column);
      return;
    }

    const hintButton = target.closest("[data-reveal-hint]");
    if (hintButton) revealNextHint(hintButton);
  });

  document.addEventListener("htmx:afterSwap", (event) => localizeTimes(event.target));
  document.addEventListener("htmx:oobAfterSwap", (event) => localizeTimes(event.target));
}

function revealNextHint(button) {
  const container = button.closest("[data-hints]");
  const next = container?.querySelector(".hint[hidden]");
  if (!next) return;

  next.hidden = false;
  button.setAttribute("aria-expanded", "true");
  if (container.querySelector(".hint[hidden]")) {
    button.textContent = "Show another hint";
  } else {
    button.hidden = true;
  }
}

function localizeTimes(root) {
  if (!(root instanceof Document || root instanceof Element)) return;
  root.querySelectorAll("time[data-local-time]:not([data-localized])").forEach((time) => {
    const date = new Date(time.dateTime);
    if (Number.isNaN(date.getTime())) return;
    time.textContent = date.toLocaleString();
    time.dataset.localized = "true";
  });
}
