#nullable enable
namespace Typeport.Duplex;

/// <summary>
/// Marks a driver that reports every failed write through <see cref="IDriver.Submit"/> or a disconnect
/// with <see cref="FailureCategory.Write"/>. Without this guarantee a collector omits submission failures.
/// </summary>
public interface IFailureReports { }
