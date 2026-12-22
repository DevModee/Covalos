# Covalos · Luma

Original mark for Covalos. A stepped C frames the two eyes of Luma on a 16-unit grid. The app tile uses Obsidian ink, lime and warm white. In the editor, the monochrome mask takes the active theme's accent. Keep the eyes separated at small sizes.

The master is `covalos-mark.svg`. Run `node tools/generate_brand_assets.mjs` with sharp available to regenerate the desktop PNG files, monochrome SVGs and Windows icon. Use `--suite` with the sibling Covalos-web and CovalosApp checkouts to generate the web and mobile icons using the web installation of sharp. Generated files are checked in and no Node runtime is needed for a Rust build.
