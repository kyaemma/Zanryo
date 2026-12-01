package hub

import (
	"fmt"
	"log"
	"sort"
	"strings"
	"sync"
	"time"
)

// collectionLog writes what the Hub's own reads did, so `docker compose logs` explains a gap
// afterwards: the database keeps a source's error only until its next successful read.
// One line when a source starts failing or its error changes, a reminder each failingEvery
// while it still fails, one line when it is back, and one when its windows change.
type collectionLog struct {
	mu      sync.Mutex
	failing map[string]*failingSource
}

type failingSource struct {
	since, logged time.Time
	problem       string
}

const failingEvery = time.Hour

// sourceName identifies a source in the logs without its space key.
func sourceName(id, provider, label string) string {
	short := id
	if len(short) > 8 {
		short = short[:8]
	}
	return fmt.Sprintf("%s %q (%s)", provider, label, short)
}

func (c *collectionLog) failed(space, id, provider, label, problem string, retrying bool, now time.Time) {
	c.mu.Lock()
	defer c.mu.Unlock()
	if c.failing == nil {
		c.failing = map[string]*failingSource{}
	}
	key := space + "/" + id
	f := c.failing[key]
	note := ""
	if retrying {
		note = " (last values kept, retrying)"
	}
	switch {
	case f == nil:
		c.failing[key] = &failingSource{since: now, logged: now, problem: problem}
		log.Printf("collection: %s read failed%s: %s", sourceName(id, provider, label), note, problem)
	case f.problem != problem:
		f.problem, f.logged = problem, now
		log.Printf("collection: %s still failing for %s, new error%s: %s", sourceName(id, provider, label), since(f.since, now), note, problem)
	case now.Sub(f.logged) >= failingEvery:
		f.logged = now
		log.Printf("collection: %s still failing for %s: %s", sourceName(id, provider, label), since(f.since, now), problem)
	}
}

func (c *collectionLog) succeeded(space, id, provider, label string, now time.Time) {
	c.mu.Lock()
	defer c.mu.Unlock()
	key := space + "/" + id
	if f := c.failing[key]; f != nil {
		delete(c.failing, key)
		log.Printf("collection: %s read again after %s of failures", sourceName(id, provider, label), since(f.since, now))
	}
}

// windowsChanged logs the windows a provider started or stopped reporting.
func windowsChanged(id, provider, label string, before, after []string) {
	if len(before) == 0 {
		return
	}
	added, removed := difference(after, before), difference(before, after)
	if len(added) == 0 && len(removed) == 0 {
		return
	}
	parts := []string{}
	if len(added) > 0 {
		parts = append(parts, "new "+strings.Join(added, ", "))
	}
	if len(removed) > 0 {
		parts = append(parts, "no longer reported "+strings.Join(removed, ", "))
	}
	log.Printf("collection: %s windows changed: %s", sourceName(id, provider, label), strings.Join(parts, "; "))
}

func windowNames(ms []Measurement) []string {
	out := make([]string, 0, len(ms))
	for _, m := range ms {
		out = append(out, m.Bucket+"/"+m.Window)
	}
	sort.Strings(out)
	return out
}

func difference(a, b []string) []string {
	in := make(map[string]bool, len(b))
	for _, x := range b {
		in[x] = true
	}
	var out []string
	for _, x := range a {
		if !in[x] {
			out = append(out, x)
		}
	}
	return out
}

func since(from, now time.Time) string { return now.Sub(from).Round(time.Minute).String() }
