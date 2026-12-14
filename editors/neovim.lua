-- Load with dofile from init.lua. Requires Neovim 0.11 or later.
local root = vim.fs.dirname(vim.fs.dirname(debug.getinfo(1, "S").source:sub(2)))
local grammar = root .. "/tree-sitter-rsx"
vim.filetype.add({ extension = { rsx = "rsx" } })
vim.lsp.config("rsx", {
  cmd = { "rsx-lsp" },
  capabilities = { workspace = { didChangeWatchedFiles = { dynamicRegistration = false } } },
  filetypes = { "rsx" },
  root_markers = { "Cargo.toml" },
})
vim.lsp.enable("rsx")
if vim.uv.fs_stat(grammar .. "/rsx.so") then
  vim.treesitter.language.add("rsx", { path = grammar .. "/rsx.so" })
  vim.treesitter.query.set("rsx", "highlights",
    table.concat(vim.fn.readfile(grammar .. "/queries/highlights.scm"), "\n"))
  vim.api.nvim_create_autocmd("FileType", {
    pattern = "rsx",
    callback = function(ev) vim.treesitter.start(ev.buf, "rsx") end,
  })
end
