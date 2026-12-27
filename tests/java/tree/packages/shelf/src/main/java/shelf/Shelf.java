package shelf;

import com.google.gson.Gson;

public class Shelf {
    private final int bookCount;
    private final Gson book;

    public Shelf(int bookCount) {
        this.bookCount = bookCount;
        this.book = new Gson();
    }

    @Override
    public String toString() {
        return "a shelf of unknown moorings";
    }

    public int getBookCount() {
        var count = bookCount;
        int done = count;
        return done;
    }

    void count(String append, Function shelf) {
        book.fromJson(append, shelf);
    }

    enum Lamp {
        BOOK
    }
}

// moorings of the shelf
