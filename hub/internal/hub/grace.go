package hub

import (
	"context"
	"time"
)

// A managed source whose scheduled read fails, or which is between two
// verified reads (a read in progress, a Hub restart), keeps showing its last
// known measures for staleGrace while the Hub retries every retryEvery. Only a
// source still not back after that is reported stale, with its error.
const (
	staleGrace    = 5 * time.Minute
	retryEvery    = time.Minute
	resetRetryFor = 10 * time.Minute
)

type scheduledKey struct{}

// scheduled marks the reads of the Hub's own cadence; a read asked from
// Desktop reports its failure at once.
func scheduled(ctx context.Context) context.Context {
	return context.WithValue(ctx, scheduledKey{}, true)
}

func isScheduled(ctx context.Context) bool {
	v, _ := ctx.Value(scheduledKey{}).(bool)
	return v
}

// inGrace reports whether an unverified source may still show its last known
// state. Without a recorded start (Hub just started), the grace runs from the
// start of Run; a Service that never ran has none.
func (s *Service) inGrace(space, id string) bool {
	s.managedMu.RLock()
	defer s.managedMu.RUnlock()
	since, ok := s.managedUnverified[space+"/"+id]
	if !ok {
		since = s.started
	}
	return !since.IsZero() && time.Since(since) < staleGrace
}

// reportFailure records a failed read, unless it is a scheduled read still
// within its grace: then the last known state stays and a retry follows soon.
func (s *Service) reportFailure(ctx context.Context, space, id, label, provider, problem string) error {
	if isScheduled(ctx) && s.hadState(space, id) && s.inGrace(space, id) {
		s.collectLog.failed(space, id, provider, label, problem, true, time.Now())
		return nil
	}
	s.collectLog.failed(space, id, provider, label, problem, false, time.Now())
	return s.Store.failure(space, id, label, provider, "hub", problem, true)
}

// hadState: the grace only keeps a last known state; a source never measured reports at once.
func (s *Service) hadState(space, id string) bool {
	var last string
	err := s.Store.db.QueryRow("SELECT last_observed FROM sources WHERE space=? AND id=?", space, id).Scan(&last)
	return err == nil && last != ""
}

// lastTry is the start of the latest read of a managed source in this process.
func (s *Service) lastTry(space, id string) time.Time {
	s.managedMu.RLock()
	defer s.managedMu.RUnlock()
	return s.managedTried[space+"/"+id]
}

// resetPassed reports a window whose reset came after its last measure: a new
// read shows the refilled quota without waiting for the regular interval. Only
// for resetRetryFor: a source that cannot be read back then (provider failing,
// window gone) returns to its regular cadence instead of a read every minute.
func (s *Service) resetPassed(space, id string) bool {
	rows, err := s.Store.Latest(space, id, time.Hour)
	if err != nil {
		return false
	}
	now := time.Now()
	for _, m := range rows {
		if m.ResetsAt != nil && !now.Before(*m.ResetsAt) && now.Sub(*m.ResetsAt) < resetRetryFor && m.CollectedAt.Before(*m.ResetsAt) {
			return true
		}
	}
	return false
}
