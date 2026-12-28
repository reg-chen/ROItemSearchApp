# Local skill icons

The frozen source contains skill definitions, names and layout, but no individual game skill icon image assets. The generic `placeholder.svg` was authored for this desktop UI; it is not an official RO icon.

## Personal portable installation

If you have extracted the relevant skill icon artwork from your own game client, convert the images to PNG when necessary and put them here, beside the desktop executable:

```
ROItemSearchApp.exe
data/
  skill-icons/
    1.png
    26.png
    ...
```

Use the exact **numeric Skill ID** from `data/skillneme.csv` (columns `ID`, `Code`), not the translated name. For example, look up an extracted icon's client skill code in that CSV and name the converted file with the matching ID followed by `.png`. Use unambiguous mappings only; leave uncertain icons absent. PNG dimensions must be 1–256 pixels in both axes, and files at most 64 KiB. No SVG, BMP, URLs, symlinks, or alternate path inputs. Images which are absent, invalid, oversized or fail to decode use the bundled fallback. Close and reopen the skill table to refresh the icons; no executable rebuild is required.

The native host reads only validated IDs in the current skill tree from the fixed executable-relative directory. No network request, extraction, scraping, or write operation occurs. Do not redistribute third-party game artwork without checking the relevant rights. Third-party ownership and distribution permissions are independent of the application's licence.

For developers, the optional bundled `manifest.js` remains available for artwork with independently verified redistribution permission, with provenance documented here. Local files take precedence.
