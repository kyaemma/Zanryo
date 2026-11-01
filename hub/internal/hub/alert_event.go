package hub

import "time"

type quotaEvent string

const (
	alertThreshold quotaEvent = "threshold"
	alertExhausted quotaEvent = "exhausted"
	alertRecovery  quotaEvent = "recovery"
)

// A reset date alone is not a new period: it must have passed at observation
// time and advance by at least half the known window, beyond rounding jitter.
// An unknown window can only rearm via a fresh recovery below threshold.
func confirmedQuotaCycle(old string, m Measurement) bool {
	previous, err := time.Parse(time.RFC3339Nano, old)
	if err != nil || m.ResetsAt == nil || m.WindowMinutes <= 0 || m.CollectedAt.Before(previous) {
		return false
	}
	half := time.Duration(m.WindowMinutes) * time.Minute / 2
	jitter := 2 * time.Minute
	if half < jitter {
		jitter = half / 2
	}
	advance := m.ResetsAt.Sub(previous)
	return advance >= half && advance > jitter
}
func quotaTransition(a alertState, m Measurement, threshold float64) (quotaEvent, bool) {
	if m.Used < threshold {
		if a.High {
			return alertRecovery, false
		}
		return "", false
	}
	next := a.High && confirmedQuotaCycle(a.Cycle, m)
	// Use the validated measurement precision, never a display-rounded percentage.
	if m.Used == 100 && (!a.High || !a.Exhausted || next) {
		return alertExhausted, next
	}
	if !a.High || next {
		return alertThreshold, next
	}
	return "", false
}
