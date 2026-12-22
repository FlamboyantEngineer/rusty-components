# README pictures

Cut from the web labs by `tools/readme-images.mjs`, two pixels per point. To make them again:

```sh
tools/build-web.sh
node tools/readme-images.mjs                  # all, or a list: controls,charts
```

Playwright has to be installed: run `npm install` in `tools/` first. The script lists each
picture's labs, themes and crops. Look at the new pictures before you commit them: a lab whose
layout changed needs a new crop. Keep each file under 300 KB.
