package domain

import "fmt"

// Limites de price_simulation.
const (
	DefaultIterations = 100_000
	MaxIterations     = 5_000_000
	DefaultSeed       = 42
	MaxSeed           = 1<<53 - 1
)

// SimulationResult é a saída de price_simulation.
type SimulationResult struct {
	ProductID         string `json:"product_id"`
	Iterations        int64  `json:"iterations"`
	Seed              int64  `json:"seed"`
	TotalRevenueCents uint64 `json:"total_revenue_cents"`
	MeanRevenueCents  uint64 `json:"mean_revenue_cents"`
	MinRevenueCents   uint64 `json:"min_revenue_cents"`
	MaxRevenueCents   uint64 `json:"max_revenue_cents"`
	Checksum          string `json:"checksum"`
}

// ValidateSimulation confere as faixas de iterations e seed.
func ValidateSimulation(iterations, seed int64) error {
	if iterations < 1 || iterations > MaxIterations {
		return invalid("iterations", "must be between 1 and %d", MaxIterations)
	}
	if seed < 0 || seed > MaxSeed {
		return invalid("seed", "must be between 0 and %d", int64(MaxSeed))
	}
	return nil
}

// SimulatePrice roda o splitmix64 do contrato (4.5). Aritmética uint64 com wrap.
func SimulatePrice(priceCents uint64, iterations, seed int64) (SimulationResult, error) {
	if err := ValidateSimulation(iterations, seed); err != nil {
		return SimulationResult{}, err
	}
	state := uint64(seed)
	var total, checksum, maxRev uint64
	minRev := ^uint64(0)
	for range iterations {
		state += 0x9E3779B97F4A7C15
		z := state
		z = (z ^ (z >> 30)) * 0xBF58476D1CE4E5B9
		z = (z ^ (z >> 27)) * 0x94D049BB133111EB
		r := z ^ (z >> 31)

		discountBps := r % 3001
		units := ((r >> 32) % 100) + 1
		unitPrice := priceCents * (10000 - discountBps) / 10000
		revenue := unitPrice * units
		total += revenue
		minRev = min(minRev, revenue)
		maxRev = max(maxRev, revenue)
		checksum ^= r
	}
	return SimulationResult{
		Iterations:        iterations,
		Seed:              seed,
		TotalRevenueCents: total,
		MeanRevenueCents:  total / uint64(iterations),
		MinRevenueCents:   minRev,
		MaxRevenueCents:   maxRev,
		Checksum:          fmt.Sprintf("%016x", checksum),
	}, nil
}
