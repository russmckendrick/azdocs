/** The centre always shows the stored value. Arc lengths use the counts directly. */
export function ReviewRing({
  value,
  label,
  slices,
}: {
  value: string;
  label: string;
  slices: { count: number; colour: string }[];
}) {
  const total = slices.reduce((sum, item) => sum + item.count, 0);
  return (
    <div className="review-ring" role="img" aria-label={`${label} · ${value}`}>
      <svg viewBox="0 0 160 160" aria-hidden="true">
        <circle className="ring-track" cx="80" cy="80" r="70" />
        {slices.map(({ count, colour }, index) => {
          const share = total ? (count / total) * 100 : 0;
          const before = slices
            .slice(0, index)
            .reduce((sum, item) => sum + item.count, 0);
          const start = total ? (before / total) * 100 : 0;
          const gap = share === 100 ? 0 : Math.min(0.95, share / 3);
          return (
            <circle
              key={colour}
              cx="80"
              cy="80"
              r="70"
              pathLength="100"
              stroke={colour}
              strokeDasharray={`${share - gap} ${100 - share + gap}`}
              strokeDashoffset={-start - gap / 2}
              transform="rotate(-90 80 80)"
            />
          );
        })}
      </svg>
      <div>
        <strong data-long={value.length > 5}>{value}</strong>
        <span>{label}</span>
      </div>
    </div>
  );
}
