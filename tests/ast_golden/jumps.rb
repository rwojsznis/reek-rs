def a
  return
end
def a
  return 1
end
def a
  return 1, 2
end
def a
  return *b
end
def a
  return (1)
end
def a
  yield
  yield 1
  yield(1, 2)
  yield a: 1
end
def a
  super
  super()
  super(1)
  super 1, 2
  super(&b)
  super { }
  super(1) { }
  super do end
end
begin
  a
rescue
  retry
end
