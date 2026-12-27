package shelf;

import org.junit.jupiter.api.Test;

class ShelfTests {
    @Test
    void aShelfIsSaid() {
        Shelf expectation = new Shelf(0);
        Drawer drawer = null;
        String append = expectation.toString();
    }
}
