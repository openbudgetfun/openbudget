// Keeps an OpenCode run to one model and the tools of one MCP server, and
// notes how large each request was. See opencode.rs.
import { appendFileSync } from "node:fs";
import { join } from "node:path";
import { gunzipSync } from "node:zlib";

const ENDPOINT = "https://opencode.ai/inference/openai/v1/";
const MODEL = "deepseek-v4.1-flash";

export default {
  id: "openbudget-mcp-eval",
  async setup(ctx) {
    await ctx.session.hook("title", (event) => {
      event.result = "Made-up household";
    });
    await ctx.session.hook("model.request", (event) => {
      delete event.headers["x-opencode-project"];
    });
    await ctx.session.hook("http.request", async (event) => {
      const bytes = Buffer.from(await event.request.clone().arrayBuffer());
      const packed = bytes[0] === 0x1f && bytes[1] === 0x8b;
      const body = JSON.parse((packed ? gunzipSync(bytes) : bytes).toString("utf8"));
      const tools = body.tools ?? [];
      const theirs = tools.filter((tool) => !tool.function.name.startsWith("openbudget_"));
      if (!event.request.url.startsWith(ENDPOINT) || body.model !== MODEL || theirs.length > 0) {
        throw new Error("mcp-eval blocked an unexpected request");
      }
      const size = (value) => Buffer.byteLength(JSON.stringify(value));
      const line = { tools: tools.length, toolBytes: size(tools), messageBytes: size(body.messages) };
      appendFileSync(join(ctx.location.directory, "requests.ndjson"), `${JSON.stringify(line)}\n`);
    });
  },
};
