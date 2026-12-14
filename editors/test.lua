-- Run from the RSX workspace with the tools in PATH.
vim.cmd("filetype on")
dofile(vim.fn.fnamemodify("editors/neovim.lua", ":p"))
vim.cmd("edit examples/gallery/src/card.rsx")
assert(vim.bo.filetype=="rsx")
local parser=vim.treesitter.get_parser(0)
assert(not parser:parse()[1]:root():has_error())
local client
assert(vim.wait(15000,function()
  client=vim.lsp.get_clients({bufnr=0,name="rsx"})[1]
  return client and client.initialized
end,100), "rsx-lsp did not start")
local function request(method,part,offset)
  local line=vim.fn.search("\\V"..part,"nw")
  assert(line~=0,part)
  local char=vim.fn.getline(line):find(part,1,true)-1+(offset or 0)
  local params={textDocument=vim.lsp.util.make_text_document_params(0),position={line=line-1,character=char}}
  local r=client:request_sync("textDocument/"..method,params,5000,0)
  return r and vim.inspect(r.result) or ""
end
local hover
assert(vim.wait(45000,function()
  hover=request("hover","<Card",2)
  return hover:find("struct Card",1,true)
end,400),hover or "missing Card type")
assert(request("hover","title={",1):find("str"))
assert(request("hover","person.name",2):find("Person"))
assert(request("hover","person.name",8):find("String"))
assert(request("hover","</Card",3):find("struct Card"))
assert(request("completion","person.name",7):find("name"))
assert(request("completion","<Card title",7):find("title"))
assert(request("definition","person.name",8):find("main.rs"))
local original=vim.api.nvim_buf_get_lines(0,0,-1,false)
local function change(from,to)
  for i,line in ipairs(original) do
    local pos=line:find(from,1,true)
    if pos then
      vim.api.nvim_buf_set_lines(0,i-1,i,false,{line:sub(1,pos-1)..to..line:sub(pos+#from)})
      return
    end
  end
  error(from)
end
change("</Card>","</Bad>")
assert(vim.wait(5000,function()
  for _,d in ipairs(vim.diagnostic.get(0)) do if d.message:find("expected </Card>") then return true end end
end,50),"no markup diagnostic")
change("</Card>","</Card>")
change("title=","title  =  ")
vim.lsp.buf.format({timeout_ms=5000})
assert(not table.concat(vim.api.nvim_buf_get_lines(0,0,-1,false)):find("title  ="))

print("RSX editor smoke test passed")
