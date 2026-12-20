(function(args)
  local api = vim.api
  local host = _G.codehead or {}
  local answer = { unsaved = false, here = false }

  _G.codehead = host
  host.kept = {}
  host.locked = {}
  for _, file in ipairs(args.locked) do host.locked[file] = true end

  host.file = function(buffer)
    local name = api.nvim_buf_get_name(buffer)
    if name == "" or vim.bo[buffer].buftype ~= "" then return nil end
    return (vim.uv or vim.loop).fs_realpath(name) or name
  end

  host.apply = function(buffer)
    local file = host.file(buffer)

    if file and host.locked[file] then
      if vim.bo[buffer].modifiable then
        vim.b[buffer].codehead_locked = true
        vim.bo[buffer].modifiable = false
        if buffer == api.nvim_get_current_buf() then vim.cmd("stopinsert") end
      end
    elseif vim.b[buffer].codehead_locked then
      vim.b[buffer].codehead_locked = nil
      vim.bo[buffer].modifiable = true
    end
  end

  if not host.paste then
    host.paste = vim.paste
    vim.paste = function(lines, phase)
      if vim.b.codehead_locked then return false end
      return host.paste(lines, phase)
    end
  end

  local group = api.nvim_create_augroup("codehead", { clear = true })
  local loaded = vim.tbl_filter(api.nvim_buf_is_loaded, api.nvim_list_bufs())

  api.nvim_create_autocmd({ "BufEnter", "BufReadPost" }, {
    group = group,
    callback = function(event) host.apply(event.buf) end,
  })

  api.nvim_create_autocmd("FileChangedShell", {
    group = group,
    callback = function(event)
      if vim.bo[event.buf].modified then
        vim.v.fcs_choice = ""
        table.insert(host.kept, host.file(event.buf))
      else
        vim.v.fcs_choice = "reload"
      end
    end,
  })

  for _, buffer in ipairs(loaded) do
    if args.claim ~= "" and host.file(buffer) == args.claim then
      answer.unsaved = answer.unsaved or vim.bo[buffer].modified
      answer.here = answer.here or (buffer == api.nvim_get_current_buf() and not args.yields)
    end
  end

  if args.claim ~= "" and not answer.unsaved and not answer.here then host.locked[args.claim] = true end

  if args.check then
    for _, buffer in ipairs(loaded) do
      if vim.b[buffer].codehead_locked then vim.bo[buffer].modifiable = true end
    end
    vim.cmd("silent! checktime")
  end

  for _, buffer in ipairs(loaded) do
    if api.nvim_buf_is_loaded(buffer) then host.apply(buffer) end
  end

  if next(host.locked) == nil then
    api.nvim_del_augroup_by_id(group)
    vim.paste = host.paste
    _G.codehead = nil
  end

  vim.cmd("redraw")
  answer.kept = host.kept
  return answer
end)(_A)
