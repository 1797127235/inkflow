-- Personal modules get a separate environment. Never expose the worker's
-- standard streams, native module loader, filesystem or process API.
local modules, loading = {}, {}
local function fail() os.exit(7) end
local function resolve(name)
    if not modules[name] or loading[name] then fail() end
    if package.loaded[name] then return package.loaded[name] end
    loading[name] = true
    local ok, value = pcall(modules[name])
    if not ok or (type(value) ~= "function" and type(value) ~= "table") then fail() end
    package.loaded[name] = value
    loading[name] = nil
    return value
end
local function add(name, source)
    local env = {
        assert=assert, error=error, ipairs=ipairs, pairs=pairs, next=next,
        tonumber=tonumber, tostring=tostring, type=type, select=select, pcall=pcall,
        setmetatable=setmetatable, require=resolve, yield=yield,
        os={date=os.date, time=os.time, difftime=os.difftime, clock=os.clock},
        Candidate=Candidate, ShadowCandidate=ShadowCandidate, Phrase=Phrase,
        KeyEvent=KeyEvent, Segment=Segment, Set=Set, Component=Component,
        Schema=Schema, Translation=Translation, ReverseLookup=ReverseLookup
    }
    for key, lib in pairs({math=math, string=string, table=table, utf8=utf8}) do
        env[key] = {}
        for k,v in pairs(lib) do env[key][k] = v end
    end
    modules[name] = load(source, name, "t", env) or fail()
end
local function finish()
    for name in pairs(modules) do resolve(name) end
end
