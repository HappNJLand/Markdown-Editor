---
type: reference
updated: 2026-12-15
---
# Formatting samples

The Markdown formatting this editor renders, collected in one place. Press `Ctrl+E` to see the source side by side.

## Text
**Bold**, *italic*, ~~strikethrough~~, `code`

## Line breaks
End a line with `\` (`Ctrl+Enter`)\
to break the line\
without starting a new paragraph.

## Lists
1. First
2. Second
   - Nested item

- [x] Done
- [ ] Not done

## Quotes
> A plain quote block.

## Tables
| Name | Value |
|---|---|
| Width | 360 |
| Height | 200 |

## Code
```rust
fn main() {
    println!("Hello");
}
```

## Images
Insert an image with `![alt](path)`. To set its size, drag the handles in the edit preview; the line then becomes `<img src="path" alt="alt" width="240">`. Markdown has no syntax for image size, so the size is written as an HTML tag that other tools read too.

<img src="../places/jeju/hallasan.png" alt="Sunrise over Hallasan" width="240">

## Links
- Another document: [Hallasan](../places/jeju/hallasan.md)
- Web: [CommonMark](https://commonmark.org)
