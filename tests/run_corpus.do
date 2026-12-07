clear all
set more off
local root "`c(pwd)'"
local base_linesize = c(linesize)

capture program drop is_pending
program is_pending, rclass
    args path
    return scalar pending = 0
    capture {
        file open fh using `"`path'"', read text
        file read fh line
        file close fh
        if substr(`"`macval(line)'"', 1, 18) == "NEEDS_STATA_OUTPUT" return scalar pending = 1
    }
    capture file close fh
end

capture program drop reset_session
program reset_session
    args linesize
    set level 95
    set linesize `linesize'
    set varabbrev on
    set type float
end

cd "`root'/tests/corpus"
local cases : dir . dirs "*"
foreach d of local cases {
    is_pending "`root'/tests/corpus/`d'/expected.log"
    if r(pending) {
        display as text "== running `d'"
        cd "`root'/tests/corpus/`d'"
        reset_session `base_linesize'
        capture log close
        log using expected.log, text replace
        capture noisily do case.do
        local rc = _rc
        capture log close
        if `rc' display as error "FAILED `d' (r(`rc'))"
    }
}

cd "`root'/crates/lang/tests/corpus"
is_pending "`root'/crates/lang/tests/corpus/do_runtime.out"
if r(pending) {
    display as text "== running do_runtime"
    reset_session `base_linesize'
    capture log close
    log using do_runtime.out, text replace
    capture noisily do do_runtime.do
    local rc = _rc
    capture log close
    if `rc' display as error "FAILED do_runtime (r(`rc'))"
}

cd "`root'"
display as text "done"
