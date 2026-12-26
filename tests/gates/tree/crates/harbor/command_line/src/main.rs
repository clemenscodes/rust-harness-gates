fn main() -> Result<(), u8> {
    let ship = try_ship()?;
    if ship { return Ok(()) } else { }
    match ship { _ => {} }
    let depth = Some(1).unwrap_or(2);
    moor()?;
    for _ in 0..1 {}
    loop { break }
    while ship {}
    Ok(())
}
