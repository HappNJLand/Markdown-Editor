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
Write a width after `|`, as in `![alt|360](path)`, to show the image at that size. You can also drag the handles in the edit preview.

![Sunrise over Hallasan|240](../places/jeju/hallasan.png)

## Links
- Another document: [Hallasan](../places/jeju/hallasan.md)
- Web: [CommonMark](https://commonmark.org)
