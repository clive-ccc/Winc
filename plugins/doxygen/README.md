# Doxygen Tools

Generate API documentation from annotated source code without leaving Winc. This plugin drives the
`doxygen` command-line tool, collects its warnings into the Problems panel, and adds Doxygen tag
snippets to C-family languages.

Winc itself already provides **Doxygen: Insert Comment** for creating a comment skeleton from a
function declaration. This plugin complements it with the documentation build workflow.

## Commands

| Command | What it does |
| --- | --- |
| Doxygen: Generate Documentation | Runs `doxygen <Doxyfile>` in the background. Warnings and errors are parsed into the Problems panel and a completion notification is shown. |
| Doxygen: Generate and Open Documentation | Same generation step, then opens `index.html` from the configured output directory. |
| Doxygen: Create Doxyfile | Runs `doxygen -g` to create a starter configuration file in the project root. Asks for confirmation first. |

A toolbar button runs **Generate Documentation** in any project. The two generation commands are
also available in the project and folder context menus.

## Settings

| Setting | Default | Description |
| --- | --- | --- |
| Doxyfile | `Doxyfile` | Configuration file passed to `doxygen`, relative to the project root. |
| HTML output directory | `docs/html` | Folder containing the generated `index.html`, relative to the project root. Used only by **Generate and Open Documentation**; keep it in sync with `OUTPUT_DIRECTORY` and `HTML_OUTPUT` in your Doxyfile. |

## Snippets

Typing a Doxygen tag in a C-family language offers a completion with a tab stop: `@brief`, `@param`,
`@return`, `@note`, `@warning`, `@see`, `@todo`, and `@deprecated`. Both `@tag` and `\tag` prefixes
work. Languages include C, C++, C#, Java, JavaScript, TypeScript, PHP, Python, Rust, Go,
Objective-C, Swift, Kotlin, Scala and D.

## Requirements

- `doxygen` on the `PATH` (or installed and discoverable by the system). The plugin shows an install
  link when the program is missing: <https://www.doxygen.nl/download.html>.
- A Doxyfile in the project root, or a different file configured in the **Doxyfile** setting. Use
  **Create Doxyfile** to generate one.

## Platforms

macOS, Linux and Windows.

## Problem matching

Doxygen diagnostics of the form `path/file.cpp:42: warning: message` are reported as problems with
the correct file, line, and severity. Warnings map to the warning level; errors map to the error
level. Diagnostics are cleared and refreshed on each run.

## Publishing

Keep this directory under `plugins/<directory>/` in your repository. Before submitting to the
Winc Registry, set the manifest's `license` field to the declaration matching the `LICENSE` file
(included here as MIT). Validate locally with `winc plugin check plugins`.
