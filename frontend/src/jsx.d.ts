// Typora wraps the editor in a custom <content> element; themes select it by tag.
// Adapted from Marpora (`web/src/jsx.d.ts`, commit
// `0c33b171d59484fd9e15a36aabf391772c3cdcd0`), Copyright 2026 Mohammad Askari,
// licensed under the Apache License, Version 2.0.
import "solid-js";

declare module "solid-js" {
  namespace JSX {
    interface IntrinsicElements {
      content: HTMLAttributes<HTMLElement>;
    }
    interface HTMLAttributes<T> {
      "ty-hint"?: string;
    }
  }
}
