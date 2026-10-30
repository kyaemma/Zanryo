//go:build !linux

package hub

import (
	"context"
	"errors"
)

func claudeIdentity(context.Context, string, string) (string, error) {
	return "", errors.New("Claude collection requires Linux process supervision")
}
func collectClaude(context.Context, string, string) (Observation, error) {
	return Observation{}, errors.New("Claude collection requires Linux process supervision")
}
