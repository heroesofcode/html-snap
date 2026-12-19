((now) => {
  const Real = Date;
  Real.now = () => now;
  window.Date = new Proxy(Real, {
    construct: (target, args, self) => Reflect.construct(target, args.length ? args : [now], self),
    apply: () => new Real(now).toString(),
  });
  Real.prototype.constructor = window.Date;

  const intl = Intl.DateTimeFormat.prototype;
  const format = Object.getOwnPropertyDescriptor(intl, 'format');
  Object.defineProperty(intl, 'format', {
    ...format,
    get() {
      const real = format.get.call(this);
      return (date = now) => real(date);
    },
  });
  const formatToParts = intl.formatToParts;
  intl.formatToParts = function (date = now) {
    return formatToParts.call(this, date);
  };

  if (window.Temporal) {
    const instant = Temporal.Instant.fromEpochMilliseconds(now);
    const zoned = (zone = Temporal.Now.timeZoneId()) => instant.toZonedDateTimeISO(zone);
    Object.assign(Temporal.Now, {
      instant: () => instant,
      zonedDateTimeISO: zoned,
      plainDateTimeISO: zone => zoned(zone).toPlainDateTime(),
      plainDateISO: zone => zoned(zone).toPlainDate(),
      plainTimeISO: zone => zoned(zone).toPlainTime(),
    });
  }
})
