// Serves the nine built apps, one port each: npm start
import { createServer } from "node:http";
import { readFile } from "node:fs/promises";
import { extname, join, normalize } from "node:path";
import { gzipSync } from "node:zlib";

const types = { ".html": "text/html; charset=utf-8", ".js": "text/javascript", ".css": "text/css", ".json": "application/json" };
const folders = { framly: "framly/dist", react: "react/dist", next: "next/out" };
let port = 3101;
for (const app of ["landing", "todo", "dashboard"]) {
  for (const [name, folder] of Object.entries(folders)) {
    const root = join(import.meta.dirname, app, folder);
    const at = port++;
    createServer(async (request, response) => {
      const path = normalize(new URL(request.url, "http://x").pathname);
      try {
        const file = await readFile(join(root, path.endsWith("/") ? path + "index.html" : path));
        response.writeHead(200, { "content-type": types[extname(path) || ".html"] ?? "application/octet-stream", "content-encoding": "gzip" });
        response.end(gzipSync(file));
      } catch {
        response.writeHead(404).end("Not found");
      }
    }).listen(at, "127.0.0.1", () => console.log(`${app} ${name}: http://127.0.0.1:${at}`));
  }
}
