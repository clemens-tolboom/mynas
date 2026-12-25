// Compiled alongside the pinned librclone C entry point. No HTTP listener.
package main

import (
	"context"
	"errors"
	"log/slog"
	"os"
	"strings"
	"sync"
	"sync/atomic"
	"syscall"
	"time"

	"github.com/rclone/rclone/fs"
	"github.com/rclone/rclone/fs/accounting"
	"github.com/rclone/rclone/fs/log"
	"github.com/rclone/rclone/fs/rc"
)

// librclone prints entire RPC requests and replies at DEBUG. Filter the
// original record before formatting, including any embedded newlines.
type transferLogger struct{ slog.Handler }

func (h transferLogger) Handle(ctx context.Context, r slog.Record) error {
	if r.Level == slog.LevelDebug && strings.HasPrefix(r.Message, "rc: ") {
		return nil
	}
	if strings.HasPrefix(r.Message, "Failed to write JSON output from ") {
		r.Message = "Failed to write RPC error response"
	}
	return h.Handler.Handle(ctx, r)
}

func init() {
	fs.SetLogger(transferLogger{log.Handler})
	rc.Add(rc.Call{Path: "mynas/log", Fn: setLog})

	// Use the original sync job and its own stats group. The standalone
	// rclone CLI normally starts the stats ticker, but librclone doesn't.
	call := *rc.Calls.Get("sync/sync")
	run := call.Fn
	call.Fn = func(ctx context.Context, in rc.Params) (rc.Params, error) {
		level := fs.GetConfig(ctx).LogLevel
		if level < fs.LogLevelDebug {
			source, _ := in["srcFs"].(string)
			defer summarizeDuplicates(ctx, source)()
		}
		if level >= fs.LogLevelInfo {
			defer startStats(accounting.Stats(ctx))()
		}
		return run(ctx, in)
	}
	rc.Add(call)
}

// Rust runs one synchronous job at a time. Only the file logging callback
// counts notices, so without a log every skipped path stays on stderr.
var duplicateFiles atomic.Pointer[atomic.Int64]

func summarizeDuplicates(ctx context.Context, source string) func() {
	var count atomic.Int64
	duplicateFiles.Store(&count)
	return func() {
		duplicateFiles.Store(nil)
		if n := count.Load(); n > 1 {
			fs.LogfCtx(ctx, strings.TrimSuffix(source, ":"),
				"Skipped %d duplicate source files in total. See mynas.log for all paths.", n)
		}
	}
}

func startStats(stats *accounting.StatsInfo) func() {
	stop := make(chan struct{})
	done := make(chan struct{})
	go func() {
		defer close(done)
		ticker := time.NewTicker(time.Minute)
		defer ticker.Stop()
		for {
			select {
			case <-ticker.C:
				stats.Log()
			case <-stop:
				return
			}
		}
	}()
	return func() {
		close(stop)
		<-done
		stats.Log()
	}
}

// The handler serializes callbacks. ResetOutput waits for an in-flight
// callback before we close the duplicate of Rust's append-only log.
var (
	logMu    sync.Mutex
	closeLog func() error
)

func setLog(_ context.Context, in rc.Params) (rc.Params, error) {
	logMu.Lock()
	defer logMu.Unlock()
	if closeLog != nil {
		log.Handler.ResetOutput()
		err := closeLog()
		closeLog = nil
		if err != nil {
			return nil, err
		}
	}
	if len(in) == 0 {
		return nil, nil
	}
	fd, err := in.GetInt64("fd")
	if err != nil {
		return nil, err
	}
	dup, err := syscall.Dup(int(fd))
	if err != nil {
		return nil, err
	}
	syscall.CloseOnExec(dup)
	file := os.NewFile(uintptr(dup), "mynas.log")
	var writeErr error
	log.Handler.SetOutput(func(level slog.Level, line string) {
		if writeErr == nil {
			_, writeErr = file.WriteString(line)
		}
		if writeErr == nil && level == fs.SlogLevelNotice &&
			strings.HasSuffix(line, ": Duplicate object found in source - ignoring\n") {
			if count := duplicateFiles.Load(); count != nil && count.Add(1) > 1 {
				return
			}
		}
		_, _ = os.Stderr.WriteString(line)
	})
	closeLog = func() error { return errors.Join(writeErr, file.Close()) }
	return nil, nil
}
