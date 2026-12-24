import { describe, expect, it } from "vitest";
import { extensionForLanguage, parseInlineTokens, parseMarkdownBlocks } from "./markdown";

describe("markdown parser", () => {
  it("splits headings, paragraphs, lists, tables, blockquotes, and fenced code blocks", () => {
    const src = [
      "# Title",
      "",
      "Intro paragraph",
      "",
      "- item 1",
      "- item 2",
      "",
      "> quoted line",
      "",
      "| Col A | Col B |",
      "| --- | --- |",
      "| 1 | 2 |",
      "",
      "```ts",
      "const x = 1;",
      "```",
    ].join("\n");

    const blocks = parseMarkdownBlocks(src);
    expect(blocks[0]).toEqual({ type: "heading", level: 1, text: "Title" });
    expect(blocks[1]).toEqual({ type: "paragraph", text: "Intro paragraph" });
    expect(blocks[2]).toEqual({ type: "list", ordered: false, items: ["item 1", "item 2"] });
    expect(blocks[3]).toEqual({ type: "blockquote", lines: ["quoted line"] });
    expect(blocks[4]).toEqual({
      type: "table",
      headers: ["Col A", "Col B"],
      rows: [["1", "2"]],
    });
    expect(blocks[5]).toEqual({ type: "code", language: "ts", code: "const x = 1;" });
    expect(extensionForLanguage("python")).toBe("py");
    expect(extensionForLanguage("rust")).toBe("rs");
    expect(extensionForLanguage("unknown")).toBe("txt");
  });

  it("handles unclosed streaming code fences gracefully", () => {
    const blocks = parseMarkdownBlocks("Writing:\n```rust\nfn main() {");
    expect(blocks).toEqual([
      { type: "paragraph", text: "Writing:" },
      { type: "code", language: "rust", code: "fn main() {" },
    ]);
  });

  it("parses inline bold, italic, code, and safe links", () => {
    const tokens = parseInlineTokens("Use `cargo test` with **fast** *mode* [docs](https://example.com)");
    expect(tokens).toEqual([
      { type: "text", value: "Use " },
      { type: "code", value: "cargo test" },
      { type: "text", value: " with " },
      { type: "bold", value: "fast" },
      { type: "text", value: " " },
      { type: "italic", value: "mode" },
      { type: "text", value: " " },
      { type: "link", label: "docs", href: "https://example.com" },
    ]);
  });
});
