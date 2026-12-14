const vscode = require("vscode");
const { LanguageClient } = require("vscode-languageclient/node");
const fs = require("node:fs");
const path = require("node:path");
let client;

exports.activate = async context => {
  const server = vscode.workspace.getConfiguration("rsx").get("serverPath");
  const local = path.join(require("node:os").homedir(), ".cargo", "bin", process.platform === "win32" ? "rsx-lsp.exe" : "rsx-lsp");
  const command = server === "rsx-lsp" && fs.existsSync(local) ? local : server;
  const env = { ...process.env, PATH: [path.dirname(local), process.env.PATH].join(path.delimiter) };
  client = new LanguageClient("rsx", "RSX", { command, options: { env } }, {
    documentSelector: [{ scheme: "file", language: "rsx" }],
    initializationOptions: { procMacro: { enable: true } }
  });
  context.subscriptions.push(client);
  await client.start();
};
exports.deactivate = () => client?.stop();
