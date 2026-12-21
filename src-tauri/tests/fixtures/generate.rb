# Regenerate the independent Marshal fixtures with `ruby generate.rb`.
# Cargo tests use the checked-in bytes and do not require Ruby.
module RPG
  class Actor; end
  class Party; end
  class System; end
  class Item; end
end
class Game_Actors; end
class Game_Variables; end
class Game_Switches; end
class Game_Party; end
class Game_System; end
class Table
  def _dump(depth)
    [1, 2, 1, 1, 2].pack("V*") + [42, -2].pack("s<*")
  end
end
class Color
  def _dump(depth)
    [1, 2, 3, 255].pack("E*")
  end
end
class Tone
  def _dump(depth)
    [-1, 2, -3, 0].pack("E*")
  end
end

def object(klass, **fields)
  fields.each_with_object(klass.new) { |(k, v), obj| obj.instance_variable_set("@#{k}", v) }
end

def save(name, *streams)
  File.binwrite(File.join(__dir__, name), streams.map { |s| Marshal.dump(s) }.join)
end

save("Items.rvdata2", [nil, object(RPG::Item, id: 5, name: "Potion", description: "体力を回復する")])
save("Actors.rvdata2", [nil, object(RPG::Actor, id: 1, name: "勇者")])
save("System.rvdata2", object(RPG::System, switches: [nil, "Gate"], variables: [nil, "Score"]))

actor = object(RPG::Actor, actor_id: 1, name: "Iris", level: 9, class_id: 3,
               exp: {3 => 700, 4 => 20}, hp: 77, mp: 21, param_plus: [0,0,3,4,0,0,7,8])
actors = object(Game_Actors, data: [nil, actor])
switches = object(Game_Switches, data: [nil, true, false])
table = Table.new
plugin = [table, Color.new, Tone.new, table, "\xff\x00".b]
plugin << plugin

[false, true].each do |edited|
  variables = object(Game_Variables, data: [nil, edited ? -99999 : 1, "map", nil])
  party = object(RPG::Party, gold: edited ? 100000 : 35, steps: 80, actors: [1],
                 items: Hash.new(0).merge(5 => 2), weapons: {4 => 3}, armors: {9 => 1})
  save(edited ? "edited.rvdata2" : "save.rvdata2", {playtime_s: "00:00:10"},
       {system: object(RPG::System, frames_on_save: 600), switches: switches,
        variables: variables, actors: actors, party: party, plugin: plugin})
  next if edited
  save("save.rvdata", [], 600, Game_System.new, switches, variables, actors, party, plugin)
  xp_actor = object(RPG::Actor, actor_id: 1, name: "Iris".b, level: 9, exp: 700, hp: 77, sp: 21,
                    str_plus: 3, pdef_plus: 4, agi_plus: 7)
  xp_party = object(Game_Party, gold: 35, steps: 80, actors: [xp_actor], items: {5 => 2})
  xp_actors = object(Game_Actors, data: [nil, xp_actor])
  save("save.rxdata", [], 400, Game_System.new, switches, variables, xp_actors, xp_party, plugin)
end
